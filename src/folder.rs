//! Stage an ordinary ZIP file for the file-transfer protocol. No automatic extraction.
use crate::files::check_name;
use anyhow::{ensure, Context, Result};
use std::fs::{self, File, Metadata};
use std::io::{BufWriter, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use tempfile::TempDir;
use zip::{write::SimpleFileOptions, CompressionMethod, ZipWriter};

fn check_cancel(cancel: &AtomicBool) -> Result<()> {
    ensure!(!cancel.load(Ordering::Relaxed), "已取消文件夹打包");
    Ok(())
}

fn component(path: &Path) -> Result<&str> {
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .context("请选择有名称的文件夹，不支持磁盘根目录或非 UTF-8 文件名")?;
    check_name(name)?;
    Ok(name)
}

fn check_type(meta: &Metadata) -> Result<()> {
    ensure!(meta.is_dir() || meta.is_file(), "不支持符号链接或特殊文件");
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
        ensure!(
            meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0,
            "不支持目录联接或重解析点"
        );
    }
    Ok(())
}

// On Windows, hold each parent directory open without FILE_SHARE_DELETE until
// its subtree is complete, and never follow a reparse point when opening a file.
fn open_checked(path: &Path, is_dir: bool) -> Result<File> {
    let mut options = File::options();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::*;
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS);
        if is_dir {
            options
                .access_mode(FILE_READ_ATTRIBUTES)
                .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE);
        } else {
            options.share_mode(FILE_SHARE_READ);
        }
    }
    let file = options.open(path)?;
    let meta = file.metadata()?;
    check_type(&meta)?;
    ensure!(meta.is_dir() == is_dir, "文件类型在打包期间发生变化");
    if !is_dir {
        #[cfg(windows)]
        {
            use std::os::windows::io::AsRawHandle;
            use windows_sys::Win32::Storage::FileSystem::{
                GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
            };
            let mut info = BY_HANDLE_FILE_INFORMATION::default();
            // SAFETY: the file handle and output structure both outlive this call.
            if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
                return Err(std::io::Error::last_os_error().into());
            }
            ensure!(info.nNumberOfLinks <= 1, "不支持硬链接文件");
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            ensure!(meta.nlink() <= 1, "不支持硬链接文件");
        }
    }
    Ok(file)
}

struct Archive<'a> {
    zip: ZipWriter<BufWriter<File>>,
    buf: Vec<u8>,
    cancel: &'a AtomicBool,
}

impl Archive<'_> {
    fn append(&mut self, path: &Path, name: &str, depth: usize) -> Result<()> {
        check_cancel(self.cancel)?;
        ensure!(
            depth < 128 && name.len() < u16::MAX as usize,
            "目录层级过深或路径过长"
        );
        let meta = path.symlink_metadata()?;
        check_type(&meta)?;
        let mut input = open_checked(path, meta.is_dir())?;
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        if meta.is_dir() {
            self.zip.add_directory(name, opts)?;
            for entry in fs::read_dir(path)? {
                let child = entry?.path();
                let child_name = component(&child)?;
                let member = format!("{name}/{child_name}");
                self.append(&child, &member, depth + 1)
                    .with_context(|| format!("无法打包：{child_name}"))?;
            }
        } else {
            let size = input.metadata()?.len();
            self.zip
                .start_file(name, opts.large_file(size >= u32::MAX as u64))?;
            let mut left = size;
            while left > 0 {
                check_cancel(self.cancel)?;
                let n = left.min(self.buf.len() as u64) as usize;
                input.read_exact(&mut self.buf[..n])?;
                self.zip.write_all(&self.buf[..n])?;
                left -= n as u64;
            }
            ensure!(input.metadata()?.len() == size, "源文件大小已变化");
        }
        Ok(())
    }
}

/// The caller must keep the TempDir alive through completion or cancellation of transfer.
pub fn pack(dir: &Path, cancel: &AtomicBool) -> Result<(TempDir, PathBuf)> {
    check_cancel(cancel)?;
    let temp = tempfile::Builder::new().prefix("linkloom-").tempdir()?;
    let output = pack_into(dir, temp.path(), cancel)?;
    Ok((temp, output))
}

fn pack_into(dir: &Path, staging: &Path, cancel: &AtomicBool) -> Result<PathBuf> {
    ensure!(
        !dir.components().any(|p| p == Component::ParentDir),
        "目录路径不能包含 .."
    );
    let meta = dir.symlink_metadata()?;
    check_type(&meta)?;
    ensure!(meta.is_dir(), "请选择文件夹");
    let name = component(dir)?;
    let zip_name = format!("{name}.zip");
    check_name(&zip_name)?;
    let source = dir.canonicalize()?;
    ensure!(
        !staging.canonicalize()?.starts_with(&source),
        "所选目录包含系统临时目录，请改选子文件夹"
    );
    let output = staging.join(zip_name);
    let mut archive = Archive {
        zip: ZipWriter::new(BufWriter::new(File::create_new(&output)?)),
        buf: vec![0; 128 * 1024],
        cancel,
    };
    archive.append(&source, name, 0)?;
    check_cancel(cancel)?;
    archive.zip.finish()?.flush()?;
    check_cancel(cancel)?;
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;
    use zip::ZipArchive;

    #[test]
    fn stored_folder_preserves_structure_and_cleans_up() -> Result<()> {
        let parent = tempdir()?;
        let dir = parent.path().join("资料");
        fs::create_dir_all(dir.join("空目录"))?;
        fs::create_dir(dir.join("nested"))?;
        fs::write(dir.join("empty.txt"), [])?;
        let expected = vec![42; 300_000];
        fs::write(dir.join("nested/文档.bin"), &expected)?;
        let (temp, zip) = pack(&dir, &AtomicBool::new(false))?;
        assert_eq!(zip.file_name().unwrap(), "资料.zip");
        assert_eq!(
            crate::files::describe(std::slice::from_ref(&zip))?[0].name,
            "资料.zip"
        );
        {
            let mut archive = ZipArchive::new(File::open(&zip)?)?;
            assert!(archive.by_name("资料/空目录/")?.is_dir());
            assert_eq!(archive.by_name("资料/empty.txt")?.size(), 0);
            let mut file = archive.by_name("资料/nested/文档.bin")?;
            assert_eq!(file.compression(), CompressionMethod::Stored);
            let mut contents = Vec::new();
            file.read_to_end(&mut contents)?;
            assert_eq!(contents, expected);
        }
        drop(temp);
        assert!(!zip.exists());
        Ok(())
    }

    #[test]
    fn reject_invalid_selection_and_cancel() -> Result<()> {
        let parent = tempdir()?;
        let dir = parent.path().join("src");
        fs::create_dir(&dir)?;
        let file = dir.join("a.txt");
        fs::write(&file, b"test")?;
        let cancel = AtomicBool::new(false);
        assert!(pack(&file, &cancel).is_err());
        assert!(pack(&dir.join("../src"), &cancel).is_err());
        assert!(pack_into(parent.path(), &dir, &cancel).is_err());
        cancel.store(true, Ordering::Relaxed);
        assert!(pack(&dir, &cancel).is_err());
        Ok(())
    }

    #[test]
    fn reject_hard_link() -> Result<()> {
        let temp = tempdir()?;
        let file = temp.path().join("private.txt");
        fs::write(&file, b"outside")?;
        let dir = temp.path().join("public");
        fs::create_dir(&dir)?;
        fs::hard_link(file, dir.join("alias.txt"))?;
        assert!(pack(&dir, &AtomicBool::new(false)).is_err());
        Ok(())
    }
}
