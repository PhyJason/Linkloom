//! Local address hints only. Nothing stored here authenticates a peer.
use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::{ErrorKind, Read, Write},
    net::{Ipv4Addr, SocketAddr, SocketAddrV6},
    path::{Path, PathBuf},
};

const MAX_ENTRIES: usize = 128;
const MAX_FILE: u64 = 128 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Target {
    Lan { ip: Ipv4Addr },
    Relay { device_id: String, server: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Draft {
    pub alias: String,
    #[serde(default)]
    pub tag: String,
    pub target: Target,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub id: u32,
    pub alias: String,
    pub tag: String,
    pub target: Target,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Document {
    version: u8,
    next_id: u32,
    entries: Vec<Entry>,
}

impl Default for Document {
    fn default() -> Self {
        Self {
            version: 1,
            next_id: 1,
            entries: Vec::new(),
        }
    }
}

#[derive(Clone, Default, Serialize)]
pub struct Book {
    entries: Vec<Entry>,
    error: String,
    #[serde(skip)]
    path: Option<PathBuf>,
    #[serde(skip)]
    revision: Option<Vec<u8>>,
    #[serde(skip)]
    next_id: u32,
}

impl Book {
    pub fn open(path: impl Into<PathBuf>) -> Self {
        let mut book = Self {
            path: Some(path.into()),
            ..Self::default()
        };
        let _ = book.reload();
        book
    }

    pub fn reload(&mut self) -> Result<()> {
        let loaded = self
            .path
            .as_deref()
            .context("未配置设备簿存储位置")
            .and_then(read_document);
        match loaded {
            Ok((document, revision)) => {
                self.entries = document.entries;
                self.next_id = document.next_id;
                self.revision = revision;
                self.error.clear();
                Ok(())
            }
            Err(error) => {
                self.entries.clear();
                self.error = "设备簿读取失败，原文件未修改。请修复文件后重新加载。".into();
                Err(error)
            }
        }
    }

    pub fn get(&self, id: u32) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    pub fn save(&mut self, id: u32, draft: Draft) -> Result<u32> {
        let draft = normalize(draft)?;
        let mut doc = self.for_write()?;
        let id = if id == 0 {
            ensure!(doc.entries.len() < MAX_ENTRIES, "设备簿最多保存 128 条");
            let id = doc.next_id;
            doc.next_id = id.checked_add(1).context("设备簿编号已用尽")?;
            id
        } else {
            ensure!(self.get(id).is_some(), "设备已删除，请刷新列表");
            doc.entries.retain(|entry| entry.id != id);
            id
        };
        ensure!(
            doc.entries.iter().all(|entry| entry.target != draft.target),
            "这个设备地址已保存"
        );
        doc.entries.insert(
            0,
            Entry {
                id,
                alias: draft.alias,
                tag: draft.tag,
                target: draft.target,
            },
        );
        self.commit(doc)?;
        Ok(id)
    }

    pub fn remove(&mut self, id: u32) -> Result<()> {
        let mut doc = self.for_write()?;
        ensure!(self.get(id).is_some(), "设备已删除，请刷新列表");
        doc.entries.retain(|entry| entry.id != id);
        self.commit(doc)
    }

    fn for_write(&self) -> Result<Document> {
        ensure!(self.path.is_some(), "未配置设备簿存储位置");
        ensure!(self.error.is_empty(), "请先修复并重新加载设备簿");
        Ok(Document {
            version: 1,
            entries: self.entries.clone(),
            next_id: self.next_id,
        })
    }

    fn commit(&mut self, doc: Document) -> Result<()> {
        let path = self.path.as_deref().context("未配置设备簿存储位置")?;
        let parent = path
            .parent()
            .filter(|dir| !dir.as_os_str().is_empty())
            .context("设备簿存储目录无效")?;
        fs::create_dir_all(parent).context("无法创建设备簿目录")?;
        // Cooperating instances serialize comparison + replacement. Keep
        // this lock file, as unlinking it could split a held lock.
        let lock_path = path.with_extension("lock");
        ensure!(lock_path != path, "设备簿路径不能与写锁相同");
        let lock = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(lock_path)
            .context("无法打开设备簿写锁")?;
        lock.try_lock()
            .context("设备簿正在被另一实例保存，请稍后再试")?;
        if raw_file(path).context("无法核对现有设备簿")? != self.revision {
            self.error = "磁盘中的设备簿已变化，未覆盖文件。请重新加载。".into();
            bail!("磁盘中的设备簿已变化，请重新加载后再操作");
        }
        let bytes = serde_json::to_vec_pretty(&doc)?;
        ensure!(bytes.len() as u64 <= MAX_FILE, "设备簿文件过大");
        let mut temp = tempfile::NamedTempFile::new_in(parent).context("无法创建临时设备簿")?;
        temp.write_all(&bytes).context("无法写入设备簿")?;
        temp.as_file().sync_all().context("无法同步设备簿")?;
        temp.persist(path).context("无法替换设备簿文件")?;
        self.entries = doc.entries;
        self.next_id = doc.next_id;
        self.revision = Some(bytes);
        Ok(())
    }
}

fn raw_file(path: &Path) -> Result<Option<Vec<u8>>> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => ensure!(metadata.file_type().is_file(), "设备簿不是普通文件"),
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let mut raw = Vec::new();
    File::open(path)?.take(MAX_FILE + 1).read_to_end(&mut raw)?;
    ensure!(raw.len() as u64 <= MAX_FILE, "设备簿文件过大");
    Ok(Some(raw))
}

fn read_document(path: &Path) -> Result<(Document, Option<Vec<u8>>)> {
    let revision = raw_file(path).context("无法读取设备簿")?;
    let Some(raw) = revision.as_ref() else {
        return Ok((Document::default(), None));
    };
    let mut doc: Document = serde_json::from_slice(raw).context("设备簿文件格式无效")?;
    ensure!(
        doc.version == 1 && doc.next_id > 0 && doc.entries.len() <= MAX_ENTRIES,
        "设备簿版本或容量不支持"
    );
    for i in 0..doc.entries.len() {
        let entry = &doc.entries[i];
        let draft = normalize(Draft {
            alias: entry.alias.clone(),
            tag: entry.tag.clone(),
            target: entry.target.clone(),
        })?;
        ensure!(
            entry.id > 0
                && entry.id < doc.next_id
                && doc.entries[..i]
                    .iter()
                    .all(|old| old.id != entry.id && old.target != draft.target),
            "设备簿包含重复或无效记录"
        );
        let entry = &mut doc.entries[i];
        entry.alias = draft.alias;
        entry.tag = draft.tag;
        entry.target = draft.target;
    }
    Ok((doc, revision))
}

fn normalize(mut draft: Draft) -> Result<Draft> {
    draft.alias = draft.alias.trim().to_owned();
    draft.tag = draft.tag.trim().to_owned();
    ensure!(
        safe_label(&draft.alias, 1, 32) && safe_label(&draft.tag, 0, 20),
        "别名须为 1–32 个字符，标签限 20 个字符，不能包含换行或控制字符"
    );
    match &mut draft.target {
        Target::Lan { ip } => ensure!(
            crate::lan::internal(*ip) && !ip.is_loopback(),
            "请输入另一台设备的内网或虚拟网 IPv4 地址"
        ),
        Target::Relay { device_id, server } => {
            let digits: String = device_id.split_ascii_whitespace().collect();
            ensure!(crate::model::valid_id(&digits), "请输入 9 位设备 ID");
            *device_id = digits;
            *server = server.trim().to_ascii_lowercase();
            ensure!(
                relay_address(server),
                "请输入中继地址和端口，例如 relay.example.com:47831；不要附带凭据"
            );
        }
    }
    Ok(draft)
}

fn safe_label(text: &str, min: usize, max: usize) -> bool {
    (min..=max).contains(&text.chars().count())
        && text.chars().all(|c| {
            !c.is_control()
                && !matches!(c, '\u{2028}'..='\u{202e}' | '\u{200e}'..='\u{200f}' | '\u{2066}'..='\u{2069}' | '\u{061c}')
        })
}

fn relay_address(value: &str) -> bool {
    if value.len() > 255 {
        return false;
    }
    let Some((host, port)) = value.rsplit_once(':') else {
        return false;
    };
    if port.is_empty()
        || !port.bytes().all(|c| c.is_ascii_digit())
        || port.parse::<u16>().ok().is_none_or(|p| p == 0)
    {
        return false;
    }
    if host.starts_with('[') {
        // Reject scope identifiers/credentials; keep only numeric IPv6.
        return !host.contains('%') && value.parse::<SocketAddrV6>().is_ok();
    }
    if value.parse::<SocketAddr>().is_ok() {
        return true;
    }
    let host = host.strip_suffix('.').unwrap_or(host);
    !host.is_empty()
        && host.len() <= 253
        && host.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'-')
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn lan(alias: &str, ip: [u8; 4]) -> Draft {
        Draft {
            alias: alias.into(),
            tag: " 工作 ".into(),
            target: Target::Lan { ip: ip.into() },
        }
    }

    fn relay(server: &str) -> Draft {
        Draft {
            alias: "中继设备".into(),
            tag: String::new(),
            target: Target::Relay {
                device_id: "123 456 789".into(),
                server: server.into(),
            },
        }
    }

    #[test]
    fn updates_survive_reopen_and_do_not_expose_storage_metadata() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("sub/address-book.json");
        let mut book = Book::open(&path);
        assert!(!path.exists());
        let a = book.save(0, lan(" 书房 ", [192, 168, 0, 21]))?;
        let b = book.save(0, relay(" RELAY.example.test:47831 "))?;
        assert_eq!(book.entries[0].id, b);
        assert!(book.save(0, relay("relay.example.test:47831")).is_err());
        assert_eq!(book.save(a, lan("新书房", [192, 168, 0, 21]))?, a);
        let mut reopened = Book::open(&path);
        let state = serde_json::to_value(&reopened)?;
        assert_eq!(
            state,
            json!({
                "entries":[
                    {"id":a,"alias":"新书房","tag":"工作","target":{"kind":"lan","ip":"192.168.0.21"}},
                    {"id":b,"alias":"中继设备","tag":"","target":{
                        "kind":"relay","device_id":"123456789","server":"relay.example.test:47831"}}
                ],
                "error":""
            })
        );
        reopened.remove(a)?;
        let c = reopened.save(0, lan("办公室", [100, 64, 25, 2]))?;
        assert!(c > b);
        let reopened = Book::open(&path);
        assert_eq!(reopened.entries.len(), 2);
        assert!(reopened.get(a).is_none());
        assert!(reopened.get(c).is_some());
        Ok(())
    }

    #[test]
    fn refuses_bad_targets_and_extra_credential_fields() {
        for addr in [
            "relay.example.test",
            "https://relay.example.test:47831",
            "user:secret@relay.example.test:47831",
            "relay.example.test:47831/token",
            "relay.example.test:0",
            "relay.example.test:+123",
            "relay.example.test:65536",
            "[fe80::1%3]:47831",
            " [::1]:47831/ ",
            "a..b:47831",
        ] {
            assert!(normalize(relay(addr)).is_err(), "{addr}");
        }
        for addr in [
            "[::1]:47831",
            "127.0.0.1:47831",
            "relay-host:47831",
            "xn--0zwm56d.example.:47831",
        ] {
            assert!(normalize(relay(addr)).is_ok(), "{addr}");
        }
        for ip in [[127, 0, 0, 1], [203, 0, 113, 5], [255, 255, 255, 255]] {
            assert!(normalize(lan("Laptop", ip)).is_err());
        }
        assert!(normalize(lan("凭据\u{202e}行", [192, 168, 0, 21])).is_err());
        let mut secret = serde_json::to_value(relay("relay.example.test:47831")).unwrap();
        secret["target"]["pin"] = Value::String("test-secret".into());
        assert!(serde_json::from_value::<Draft>(secret).is_err());
    }

    #[test]
    fn leaves_corruption_and_stale_changes_untouched() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("address-book.json");
        let mut a = Book::open(&path);
        let mut b = Book::open(&path);
        a.save(0, lan("First", [192, 168, 0, 1]))?;
        let first = fs::read(&path)?;
        {
            let lock = OpenOptions::new()
                .write(true)
                .open(path.with_extension("lock"))?;
            lock.try_lock().context("test lock not available")?;
            assert!(a.save(0, lan("Blocked", [192, 168, 0, 2])).is_err());
            assert_eq!(fs::read(&path)?, first);
        }
        assert!(b.save(0, lan("Stale", [192, 168, 0, 2])).is_err());
        assert_eq!(fs::read(&path)?, first);
        b.reload()?;
        let id = b.save(0, lan("Second", [192, 168, 0, 2]))?;
        fs::write(&path, b"malformed")?;
        assert!(b.remove(id).is_err());
        let mut corrupt = Book::open(&path);
        assert!(!corrupt.error.is_empty());
        assert!(corrupt.entries.is_empty());
        assert!(corrupt.save(0, relay("relay.example.test:47831")).is_err());
        assert_eq!(fs::read(&path)?, b"malformed");
        fs::write(&path, first)?;
        corrupt.reload()?;
        assert!(corrupt.error.is_empty());
        assert_eq!(corrupt.entries.len(), 1);
        Ok(())
    }

    #[test]
    fn file_limit_capacity_and_unsupported_versions_do_not_rewrite() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("address-book.json");
        fs::write(&path, vec![b' '; (MAX_FILE + 1) as usize])?;
        let mut book = Book::open(&path);
        assert!(book.reload().is_err());
        assert_eq!(fs::metadata(&path)?.len(), MAX_FILE + 1);
        let doc = Document {
            version: 1,
            next_id: (MAX_ENTRIES + 1) as u32,
            entries: (0..MAX_ENTRIES)
                .map(|i| Entry {
                    id: i as u32 + 1,
                    alias: format!("Device {i}"),
                    tag: String::new(),
                    target: lan("unused", [192, 168, 0, i as u8 + 1]).target,
                })
                .collect(),
        };
        fs::write(&path, serde_json::to_vec(&doc)?)?;
        book.reload()?;
        assert!(book.save(0, relay("relay.example.test:47831")).is_err());
        let mut newer = doc;
        newer.version = 2;
        let raw = serde_json::to_vec(&newer)?;
        fs::write(&path, &raw)?;
        assert!(book.reload().is_err());
        assert_eq!(fs::read(&path)?, raw);
        Ok(())
    }
}
