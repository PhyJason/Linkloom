//! Files are streamed one at a time. A remote path is never used as a directory.
use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use tempfile::NamedTempFile;

const MAX_FILES: usize = 64;
const CHUNK: usize = 60 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Item {
    pub name: String,
    pub size: u64,
}

pub(crate) fn check_name(name: &str) -> Result<()> {
    // Leave room for a collision suffix, including on filesystems with byte limits.
    ensure!(
        !name.is_empty() && name.len() <= 240,
        "文件名须为 1–240 个 UTF-8 字节"
    );
    ensure!(
        !name.ends_with([' ', '.'])
            && !name.chars().any(|c| {
                c.is_control()
                    || r#"<>:"/\|?*"#.contains(c)
                    || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
            }),
        "文件名含有非法字符"
    );

    // Win32 reserves device names even with a suffix (NUL.txt, COM¹.zip, etc.).
    let base = name
        .split('.')
        .next()
        .unwrap()
        .trim_end()
        .to_ascii_uppercase();
    let numbered = base
        .strip_prefix("COM")
        .or_else(|| base.strip_prefix("LPT"));
    ensure!(
        !matches!(
            base.as_str(),
            "AUX" | "NUL" | "PRN" | "CON" | "CONIN$" | "CONOUT$" | "CLOCK$"
        ) && !numbered
            .is_some_and(|n| { n.chars().count() == 1 && "0123456789¹²³".contains(n) }),
        "不能使用 Windows 保留设备名"
    );
    Ok(())
}

pub fn validate(items: &[Item]) -> Result<u64> {
    ensure!(
        (1..=MAX_FILES).contains(&items.len()),
        "每次请选择 1–64 个文件"
    );
    let mut total = 0u64;
    for item in items {
        check_name(&item.name)?;
        total = total.checked_add(item.size).context("文件总大小溢出")?;
    }
    Ok(total)
}

fn describe_one(path: &Path) -> Result<Item> {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .context("无效的文件名")?;
    let meta = path
        .symlink_metadata()
        .with_context(|| format!("无法读取：{name}"))?;
    ensure!(
        meta.is_file(),
        "仅支持普通文件，不支持目录或符号链接：{name}"
    );
    Ok(Item {
        name: name.to_owned(),
        size: meta.len(),
    })
}

pub fn describe(paths: &[PathBuf]) -> Result<Vec<Item>> {
    ensure!(
        (1..=MAX_FILES).contains(&paths.len()),
        "每次请选择 1–64 个文件"
    );
    let items = paths
        .iter()
        .map(|p| describe_one(p))
        .collect::<Result<Vec<_>>>()?;
    validate(&items)?;
    Ok(items)
}

pub fn send_file(
    path: &Path,
    item: &Item,
    mut chunk: impl FnMut(&[u8]) -> Result<()>,
) -> Result<[u8; 32]> {
    ensure!(describe_one(path)? == *item, "源文件已变化，请重新选择");
    let mut file = File::open(path).with_context(|| format!("无法打开：{}", item.name))?;
    let initial = file.metadata()?;
    ensure!(
        initial.is_file() && initial.len() == item.size,
        "源文件已变化"
    );

    let mut hash = Sha256::new();
    let mut remaining = item.size;
    let mut buf = vec![0; CHUNK];
    while remaining > 0 {
        let len = remaining.min(CHUNK as u64) as usize;
        file.read_exact(&mut buf[..len])
            .context("读取失败或源文件已缩短")?;
        hash.update(&buf[..len]);
        chunk(&buf[..len])?;
        remaining -= len as u64;
    }
    let current = file.metadata()?;
    ensure!(
        current.len() == item.size && current.modified().ok() == initial.modified().ok(),
        "源文件在传输期间已变化"
    );
    Ok(hash.finalize().into())
}

pub struct Sink {
    temp: NamedTempFile,
    dest: PathBuf,
    remaining: u64,
    hash: Sha256,
}

impl Sink {
    pub fn new(dir: &Path, item: &Item) -> Result<Self> {
        check_name(&item.name)?;
        fs::create_dir_all(dir).context("无法创建接收目录")?;
        let temp = tempfile::Builder::new()
            .prefix(".linkloom-")
            .suffix(".part")
            .tempfile_in(dir)
            .context("无法在接收目录中创建临时文件")?;
        Ok(Self {
            temp,
            dest: dir.join(&item.name),
            remaining: item.size,
            hash: Sha256::new(),
        })
    }

    pub fn push(&mut self, bytes: &[u8]) -> Result<()> {
        ensure!(!bytes.is_empty() && bytes.len() <= CHUNK, "无效的文件分块");
        ensure!(
            bytes.len() as u64 <= self.remaining,
            "数据超出声明的文件大小"
        );
        self.temp
            .write_all(bytes)
            .context("写入失败，请检查磁盘空间")?;
        self.hash.update(bytes);
        self.remaining -= bytes.len() as u64;
        Ok(())
    }

    pub fn finish(mut self, digest: [u8; 32]) -> Result<PathBuf> {
        ensure!(self.remaining == 0, "接收的文件不完整");
        ensure!(
            <[u8; 32]>::from(self.hash.finalize()) == digest,
            "文件 SHA-256 校验失败"
        );
        self.temp
            .as_file()
            .sync_all()
            .context("无法保存接收到的文件")?;

        // Never check-then-overwrite: two simultaneous transfers can have the same name.
        let stem = self
            .dest
            .file_stem()
            .context("无效文件名")?
            .to_string_lossy();
        let ext = self
            .dest
            .extension()
            .map(|s| format!(".{}", s.to_string_lossy()))
            .unwrap_or_default();
        let mut target = self.dest.clone();
        for n in 1..=10_000 {
            match self.temp.persist_noclobber(&target) {
                Ok(_) => return Ok(target),
                Err(e)
                    if e.error.kind() == ErrorKind::AlreadyExists
                        || target.symlink_metadata().is_ok() =>
                {
                    self.temp = e.file;
                    target = self.dest.with_file_name(format!("{stem} ({n}){ext}"));
                }
                Err(e) => return Err(e.error).context("无法保存接收到的文件"),
            }
        }
        bail!("同名文件过多，请更换接收目录")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn item(name: &str, size: u64) -> Item {
        Item {
            name: name.into(),
            size,
        }
    }

    #[test]
    fn reject_bad_offers_before_creating_files() -> Result<()> {
        let dir = tempdir()?;
        let output = dir.path().join("inbox");
        for name in [
            "",
            ".",
            "..",
            "../out",
            r"..\out",
            r"C:\out",
            r"\\server\x",
            "/etc",
            "a:stream",
            "a\nb",
            "nul.txt",
            "PRN .txt",
            "com1",
            "lpt².txt",
            "CONOUT$",
            "a?",
            "b.",
            "c ",
            "a\u{202e}txt.exe",
            &"a".repeat(241),
        ] {
            assert!(validate(&[item(name, 0)]).is_err(), "{name}");
            assert!(Sink::new(&output, &item(name, 0)).is_err(), "{name}");
        }
        assert!(!output.exists());
        assert!(validate(&[]).is_err());
        assert!(validate(&vec![item("x", 1); 65]).is_err());
        assert!(validate(&[item("x", u64::MAX), item("y", 1)]).is_err());
        assert_eq!(validate(&[item(".env", 3), item("中文 🐾.jpg", 5)])?, 8);
        assert!(describe(&[dir.path().to_owned()]).is_err());
        Ok(())
    }

    #[test]
    fn empty_and_multichunk_round_trip() -> Result<()> {
        let dir = tempdir()?;
        let paths = [dir.path().join("空"), dir.path().join("内容.bin")];
        fs::write(&paths[0], [])?;
        fs::write(&paths[1], vec![7; CHUNK * 2 + 1])?;
        let items = describe(&paths)?;
        assert_eq!(items[0], item("空", 0));
        let output = dir.path().join("inbox");
        for (path, entry) in paths.iter().zip(items.iter()) {
            let mut sink = Sink::new(&output, entry)?;
            let hash = send_file(path, entry, |bytes| sink.push(bytes))?;
            assert!(!output.join(&entry.name).exists());
            let target = sink.finish(hash)?;
            assert_eq!(fs::read(path)?, fs::read(target)?);
        }
        Ok(())
    }

    #[test]
    fn aborted_or_bad_transfers_are_removed() -> Result<()> {
        let dir = tempdir()?;
        let make = || Sink::new(dir.path(), &item("x", 1));
        drop(make()?);
        assert!(make()?.push(b"ab").is_err());
        assert!(make()?.finish(Sha256::digest([]).into()).is_err());
        let mut s = make()?;
        s.push(b"a")?;
        assert!(s.finish([0; 32]).is_err());
        assert_eq!(fs::read_dir(dir.path())?.count(), 0);
        Ok(())
    }

    #[test]
    fn refuse_changed_source() -> Result<()> {
        let dir = tempdir()?;
        let path = dir.path().join("x");
        fs::write(&path, b"abc")?;
        assert!(send_file(&path, &item("x", 1), |_| Ok(())).is_err());
        assert!(send_file(&path, &item("x", 3), |_| {
            fs::write(&path, b"abcd")?;
            Ok(())
        })
        .is_err());
        Ok(())
    }

    #[test]
    fn simultaneous_same_name_never_overwrites() -> Result<()> {
        let dir = tempdir()?;
        let original = dir.path().join("预算.xlsx");
        fs::write(&original, b"original")?;
        let start = std::sync::Arc::new(std::sync::Barrier::new(4));
        let mut handles = vec![];
        for i in 1..=4u8 {
            let mut sink = Sink::new(dir.path(), &item("预算.xlsx", 1))?;
            sink.push(&[i])?;
            let start = start.clone();
            handles.push(std::thread::spawn(move || {
                start.wait();
                sink.finish(Sha256::digest([i]).into())
            }));
        }
        for (i, h) in handles.into_iter().enumerate() {
            assert_eq!(fs::read(h.join().unwrap()?)?, [i as u8 + 1]);
        }
        assert_eq!(fs::read(original)?, b"original");
        assert_eq!(fs::read_dir(dir.path())?.count(), 5);
        Ok(())
    }
}
