//! Files are streamed one at a time. A remote path is never used as a directory.
use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
#[cfg(any(unix, test))]
use std::fs::OpenOptions;
use std::fs::{self, File};
#[cfg(any(unix, test))]
use std::io::{self, Seek, SeekFrom};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use tempfile::NamedTempFile;

const MAX_FILES: usize = 64;
const CHUNK: usize = 60 * 1024;
const MAX_TARGETS: usize = 10_000;
const SCAN_AFTER: usize = 16;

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

// A directory iterator discovers a dense run of occupied suffixes in one
// pass. This is only a hint; it is never used to permit overwriting.
fn occupied_suffixes(dir: &Path, stem: &str, ext: &str) -> Vec<bool> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let prefix = format!("{stem} (");
    let ending = format!("){ext}");
    let mut occupied = vec![false; MAX_TARGETS];
    for entry in entries.take(100_000).flatten() {
        let file = entry.file_name();
        if let Some(n) = file
            .to_str()
            .and_then(|s| s.strip_prefix(&prefix))
            .and_then(|s| s.strip_suffix(&ending))
            .filter(|s| {
                (1..=4).contains(&s.len())
                    && !s.starts_with('0')
                    && s.bytes().all(|b| b.is_ascii_digit())
            })
            .and_then(|s| s.parse::<usize>().ok())
        {
            occupied[n] = true;
        }
    }
    occupied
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

#[cfg(any(unix, test))]
fn copy_noclobber(temp: &mut NamedTempFile, target: &Path) -> io::Result<()> {
    // O_CREAT | O_EXCL atomically claims the name and refuses symlinks (POSIX),
    // without relying on link(2), which returns EPERM on Android sdcardfs / FAT.
    let mut dst = OpenOptions::new().write(true).create_new(true).open(target)?;
    let result = (|| -> io::Result<()> {
        let src = temp.as_file_mut();
        src.seek(SeekFrom::Start(0))?;
        io::copy(src, &mut dst)?;
        dst.sync_all()
    })();
    drop(dst);
    if result.is_err() {
        let _ = fs::remove_file(target);
    }
    result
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

    pub fn finish(self, digest: [u8; 32]) -> Result<PathBuf> {
        self.finish_after::<SCAN_AFTER>(digest)
    }

    fn finish_after<const SCAN: usize>(mut self, digest: [u8; 32]) -> Result<PathBuf> {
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
        let mut occupied = Vec::new();
        for rescan in [false, true] {
            for n in if rescan {
                SCAN..MAX_TARGETS
            } else {
                0..MAX_TARGETS
            } {
                if !rescan && n == SCAN {
                    if let Some(dir) = self.dest.parent() {
                        occupied = occupied_suffixes(dir, &stem, &ext);
                    }
                }
                if occupied.get(n).copied().unwrap_or(false) != rescan {
                    continue;
                }
                let target = if n == 0 {
                    self.dest.clone()
                } else {
                    self.dest.with_file_name(format!("{stem} ({n}){ext}"))
                };
                match self.temp.persist_noclobber(&target) {
                    Ok(_) => return Ok(target),
                    Err(e)
                        if e.error.kind() == ErrorKind::AlreadyExists
                            || target.symlink_metadata().is_ok() =>
                    {
                        self.temp = e.file;
                    }
                    #[cfg(unix)]
                    Err(e)
                        if matches!(
                            e.error.kind(),
                            ErrorKind::PermissionDenied | ErrorKind::Unsupported
                        ) || e.error.raw_os_error() == Some(18) =>
                    {
                        self.temp = e.file;
                        match copy_noclobber(&mut self.temp, &target) {
                            Ok(()) => return Ok(target),
                            Err(err)
                                if err.kind() == ErrorKind::AlreadyExists
                                    || target.symlink_metadata().is_ok() => {}
                            Err(err) => return Err(err).context("无法保存接收到的文件"),
                        }
                    }
                    Err(e) => return Err(e.error).context("无法保存接收到的文件"),
                }
            }
            // If no free hint worked, retry skipped candidates in case any
            // were deleted while this upload was completing.
            if occupied.is_empty() {
                break;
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

    /// Local isolated microbenchmark, not a network or device throughput test.
    #[test]
    #[ignore = "synthetic filesystem benchmark; run explicitly with --ignored --nocapture"]
    fn benchmark_receive_path() -> Result<()> {
        use std::time::Instant;
        let dir = tempdir()?;
        for (name, chunk, count) in [("normal", CHUNK, 1024usize), ("short", 256, 16384)] {
            let bytes = vec![0x9b; chunk];
            let mut hash = Sha256::new();
            for _ in 0..count {
                hash.update(&bytes);
            }
            let digest = hash.finalize().into();
            let mut samples = Vec::new();
            for n in 0..5 {
                let start = Instant::now();
                let item = item(&format!("{name}-{n}"), (chunk * count) as u64);
                let mut sink = Sink::new(dir.path(), &item)?;
                for _ in 0..count {
                    sink.push(&bytes)?;
                }
                let path = sink.finish(digest)?;
                samples.push(start.elapsed());
                fs::remove_file(path)?;
            }
            samples.sort();
            eprintln!(
                "rx/{name}: chunks={count}, bytes={}, median={:.3}ms",
                chunk * count,
                samples[2].as_secs_f64() * 1000.
            );
        }
        let name = "duplicate.bin";
        fs::write(dir.path().join(name), [])?;
        for n in 1..=2048 {
            fs::write(dir.path().join(format!("duplicate ({n}).bin")), [])?;
        }
        let mut samples = [Vec::new(), Vec::new()];
        for round in 0..5 {
            // Each pair gets the same synthetic directory. Alternate the
            // order so caching and background I/O do not favor one path.
            for i in [round % 2, 1 - round % 2] {
                let start = Instant::now();
                let sink = Sink::new(dir.path(), &item(name, 0))?;
                let digest = Sha256::digest([]).into();
                let path = if i == 0 {
                    sink.finish_after::<MAX_TARGETS>(digest)?
                } else {
                    sink.finish(digest)?
                };
                samples[i].push(start.elapsed());
                assert_eq!(path.file_name().unwrap(), "duplicate (2049).bin");
                fs::remove_file(path)?;
            }
        }
        let [without, with] = samples.map(|mut s| {
            s.sort();
            s[2].as_secs_f64() * 1000.
        });
        eprintln!("rx/collision: existing=2049 no_scan={without:.3}ms with_scan={with:.3}ms speedup={:.2}x", without / with);
        Ok(())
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

    #[test]
    fn copy_noclobber_preserves_contents_and_never_overwrites() -> Result<()> {
        let dir = tempdir()?;
        let existing = dir.path().join("keep.bin");
        fs::write(&existing, b"original")?;
        let mut temp = NamedTempFile::new_in(dir.path())?;
        temp.write_all(b"replacement")?;
        assert_eq!(
            copy_noclobber(&mut temp, &existing).unwrap_err().kind(),
            ErrorKind::AlreadyExists
        );
        assert_eq!(fs::read(&existing)?, b"original");

        let fresh = dir.path().join("fresh.bin");
        copy_noclobber(&mut temp, &fresh)?;
        assert_eq!(fs::read(&fresh)?, b"replacement");

        let race = dir.path().join("race.bin");
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(4));
        let mut handles = vec![];
        for i in 1..=4u8 {
            let mut t = NamedTempFile::new_in(dir.path())?;
            t.write_all(&vec![i; 4096])?;
            let path = race.clone();
            let b = barrier.clone();
            handles.push(std::thread::spawn(move || {
                b.wait();
                copy_noclobber(&mut t, &path).map(|()| i)
            }));
        }
        let mut winners = vec![];
        let mut exists = 0;
        for h in handles {
            match h.join().unwrap() {
                Ok(i) => winners.push(i),
                Err(e) if e.kind() == ErrorKind::AlreadyExists => exists += 1,
                Err(e) => return Err(e.into()),
            }
        }
        assert_eq!(winners.len(), 1);
        assert_eq!(exists, 3);
        assert_eq!(fs::read(&race)?, vec![winners[0]; 4096]);
        Ok(())
    }

    #[test]
    fn dense_collisions_preserve_holes_and_originals() -> Result<()> {
        let dir = tempdir()?;
        let original = dir.path().join("预 算.xlsx");
        fs::write(&original, b"original")?;
        for n in 1..=60 {
            if n != 32 {
                fs::write(dir.path().join(format!("预 算 ({n}).xlsx")), n.to_string())?;
            }
        }
        // These are distinct basenames, not candidate 32.
        fs::write(dir.path().join("预 算 (032).xlsx"), b"zero")?;
        fs::write(dir.path().join("预 算 (32).xlsx.tmp"), b"temp")?;
        let make = || -> Result<Sink> {
            let mut sink = Sink::new(dir.path(), &item("预 算.xlsx", 1))?;
            sink.push(b"a")?;
            Ok(sink)
        };
        let result = make()?.finish(Sha256::digest(b"a").into())?;
        assert_eq!(result.file_name().unwrap(), "预 算 (32).xlsx");
        let next = make()?.finish(Sha256::digest(b"a").into())?;
        assert_eq!(next.file_name().unwrap(), "预 算 (61).xlsx");
        assert_eq!(fs::read(original)?, b"original");
        assert_eq!(fs::read(dir.path().join("预 算 (31).xlsx"))?, b"31");
        assert_eq!(fs::read(dir.path().join("预 算 (032).xlsx"))?, b"zero");
        Ok(())
    }
}
