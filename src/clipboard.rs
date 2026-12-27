//! The caller opts in for one paired session. This module never runs a watcher.
//! Only ordinary local files (copy, never cut) and bounded plain text are supported.
use anyhow::{ensure, Context, Result};
use std::{
    fs,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    time::Duration,
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::{GlobalFree, HGLOBAL, HWND},
        Storage::FileSystem::{
            GetDriveTypeW, FILE_ATTRIBUTE_DEVICE, FILE_ATTRIBUTE_OFFLINE,
            FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS, FILE_ATTRIBUTE_RECALL_ON_OPEN,
            FILE_ATTRIBUTE_REPARSE_POINT,
        },
        System::{
            DataExchange::*,
            Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GHND},
            Ole::{CF_HDROP, CF_UNICODETEXT, DROPEFFECT_COPY, DROPEFFECT_LINK},
            WindowsProgramming::{DRIVE_FIXED, DRIVE_RAMDISK, DRIVE_REMOVABLE},
        },
        UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, HWND_MESSAGE},
    },
};

const TEXT: u32 = CF_UNICODETEXT as u32;
const FILES: u32 = CF_HDROP as u32;
const MAX_TEXT: usize = 16 * 1024;
const MAX_FILES: usize = 64;
const MAX_DROP: usize = 1024 * 1024;
const HEADER: usize = 20; // DROPFILES: DWORD, POINT, BOOL, BOOL (including on x64).
const EXCLUDE: &str = "ExcludeClipboardContentFromMonitorProcessing";
const EFFECT: &str = "Preferred DropEffect";

#[derive(Debug)]
pub enum Content {
    Text(String),
    Files(Vec<PathBuf>),
}

pub fn sequence() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

struct Open(HWND);
impl Open {
    fn acquire(write: bool) -> Result<Self> {
        // EmptyClipboard requires a real owner. A message-only window on this
        // thread has no UI and is needed only for immediate, non-delayed data.
        let owner = if write {
            let h = unsafe {
                CreateWindowExW(
                    0,
                    w!("STATIC"),
                    null(),
                    0,
                    0,
                    0,
                    0,
                    0,
                    HWND_MESSAGE,
                    null_mut(),
                    null_mut(),
                    null(),
                )
            };
            ensure!(!h.is_null(), "无法创建剪贴板所有者");
            h
        } else {
            null_mut()
        };
        for _ in 0..5 {
            if unsafe { OpenClipboard(owner) } != 0 {
                return Ok(Self(owner));
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        if !owner.is_null() {
            unsafe {
                DestroyWindow(owner);
            }
        }
        anyhow::bail!("剪贴板正被其他程序占用")
    }
}
impl Drop for Open {
    fn drop(&mut self) {
        unsafe {
            CloseClipboard();
            if !self.0.is_null() {
                DestroyWindow(self.0);
            }
        }
    }
}

fn registered(name: &str) -> Result<u32> {
    let wide: Vec<_> = name.encode_utf16().chain([0]).collect();
    let id = unsafe { RegisterClipboardFormatW(wide.as_ptr()) };
    ensure!(id != 0, "无法注册剪贴板格式");
    Ok(id)
}

fn has(format: u32) -> bool {
    unsafe { IsClipboardFormatAvailable(format) != 0 }
}

// Borrow only HGLOBAL-backed formats while open, and never free their memory.
fn bytes(_guard: &Open, format: u32, max: usize) -> Result<Vec<u8>> {
    unsafe {
        let h = GetClipboardData(format);
        ensure!(!h.is_null(), "剪贴板数据不可用");
        let size = GlobalSize(h);
        ensure!(size > 0 && size <= max, "剪贴板数据为空或过大");
        let ptr = GlobalLock(h);
        ensure!(!ptr.is_null(), "剪贴板读取失败");
        let copy = std::slice::from_raw_parts(ptr.cast::<u8>(), size).to_vec();
        GlobalUnlock(h);
        Ok(copy)
    }
}

fn flag(guard: &Open, format: u32) -> Option<u32> {
    let data = bytes(guard, format, 64).ok()?;
    Some(u32::from_le_bytes(data.get(..4)?.try_into().ok()?))
}

fn private_format(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    [
        "password",
        "keepass",
        "bitwarden",
        "concealed",
        "confidential",
        "clipboard viewer ignore",
        "sensitive",
    ]
    .iter()
    .any(|tag| name.contains(tag))
}
fn excluded(guard: &Open) -> Result<bool> {
    if has(registered(EXCLUDE)?) {
        return Ok(true);
    }
    // Inspect only registered format names, never the payload of app-defined
    // password formats. Unmarked plain text cannot be identified as sensitive.
    let mut id = 0;
    let mut name = [0u16; 256];
    loop {
        id = unsafe { EnumClipboardFormats(id) };
        if id == 0 {
            break;
        }
        if id < 0xc000 {
            continue;
        }
        let len = unsafe { GetClipboardFormatNameW(id, name.as_mut_ptr(), name.len() as i32) };
        if len <= 0 || private_format(&String::from_utf16_lossy(&name[..len as usize])) {
            return Ok(true);
        }
    }
    for name in ["CanIncludeInClipboardHistory", "CanUploadToCloudClipboard"] {
        let id = registered(name)?;
        if has(id) && flag(guard, id) != Some(1) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn wide_bytes(s: &str) -> Vec<u8> {
    s.encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect()
}
fn decode_wide(b: &[u8]) -> Vec<u16> {
    b.as_chunks::<2>()
        .0
        .iter()
        .map(|v| u16::from_le_bytes(*v))
        .collect()
}
fn decode_text(b: &[u8]) -> Result<String> {
    let units = decode_wide(b);
    let end = units
        .iter()
        .position(|u| *u == 0)
        .context("剪贴板文字缺少结束符")?;
    let s = String::from_utf16(&units[..end])?;
    ensure!(s.len() <= MAX_TEXT, "共享文字不能超过 16 KiB");
    Ok(s)
}

// Check syntax before any file API: never resolve UNC/device paths, alternate
// streams, drive-relative paths, parent references or reserved DOS device names.
fn local_syntax(s: &str) -> Result<()> {
    let b = s.as_bytes();
    ensure!(
        b.len() > 3 && b[0].is_ascii_alphabetic() && &b[1..3] == b":\\",
        "仅支持本地盘绝对路径"
    );
    ensure!(s.encode_utf16().count() < 32767, "文件路径过长");
    for component in s[3..].split('\\') {
        crate::files::check_name(component)?;
    }
    Ok(())
}
fn validate(path: &Path) -> Result<&str> {
    let s = path.to_str().context("文件路径不是 Unicode")?;
    local_syntax(s)?;
    let root = [s.as_bytes()[0] as u16, 58, 92, 0];
    ensure!(
        matches!(
            unsafe { GetDriveTypeW(root.as_ptr()) },
            DRIVE_FIXED | DRIVE_REMOVABLE | DRIVE_RAMDISK
        ),
        "不支持映射盘或网络驱动器"
    );
    let mut current = PathBuf::from(&s[..3]);
    for component in s[3..].split('\\') {
        current.push(component);
        let meta = fs::symlink_metadata(&current).context("复制的文件不可用")?;
        let forbidden = FILE_ATTRIBUTE_REPARSE_POINT
            | FILE_ATTRIBUTE_DEVICE
            | FILE_ATTRIBUTE_OFFLINE
            | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS
            | FILE_ATTRIBUTE_RECALL_ON_OPEN;
        ensure!(
            meta.file_attributes() & forbidden == 0,
            "不支持链接、设备或云端占位文件"
        );
        if current == path {
            ensure!(meta.is_file(), "仅支持普通文件，文件夹请手动发送");
        } else {
            ensure!(meta.is_dir(), "无效文件路径");
        }
    }
    Ok(s)
}

fn parse_drop(b: &[u8]) -> Result<Vec<PathBuf>> {
    ensure!(
        (HEADER + 4..=MAX_DROP).contains(&b.len()),
        "文件列表大小无效"
    );
    let offset = u32::from_le_bytes(b[..4].try_into()?) as usize;
    ensure!(
        offset >= HEADER
            && offset <= b.len() - 4
            && offset.is_multiple_of(2)
            && b[16..20] != [0; 4],
        "仅支持 Unicode 文件列表"
    );
    let wide = decode_wide(&b[offset..]);
    let mut rest = wide.as_slice();
    let mut paths = Vec::new();
    loop {
        let len = rest
            .iter()
            .position(|u| *u == 0)
            .context("文件列表不完整")?;
        if len == 0 {
            break;
        }
        ensure!(
            paths.len() < MAX_FILES && len < 32767,
            "最多复制 64 个文件且路径不能过长"
        );
        let path = String::from_utf16(&rest[..len])?;
        local_syntax(&path)?;
        paths.push(PathBuf::from(path));
        rest = &rest[len + 1..];
    }
    ensure!(!paths.is_empty(), "文件列表为空");
    Ok(paths)
}
fn encode_drop(paths: &[PathBuf]) -> Result<Vec<u8>> {
    ensure!(
        (1..=MAX_FILES).contains(&paths.len()),
        "每次复制 1–64 个文件"
    );
    let mut bytes = vec![0; HEADER];
    bytes[..4].copy_from_slice(&(HEADER as u32).to_le_bytes());
    bytes[16] = 1;
    for path in paths {
        bytes.extend(wide_bytes(validate(path)?));
        ensure!(bytes.len() <= MAX_DROP - 2, "文件列表过大");
    }
    bytes.extend([0, 0]);
    Ok(bytes)
}

fn copy_effect(flag: Option<u32>) -> bool {
    // Explorer may offer "copy or create a link"; only publish a copy.
    flag.is_some_and(|v| v == DROPEFFECT_COPY || v == (DROPEFFECT_COPY | DROPEFFECT_LINK))
}
pub fn read() -> Result<Option<Content>> {
    let guard = Open::acquire(false)?;
    if excluded(&guard)? {
        return Ok(None);
    }
    if has(FILES) {
        let effect = registered(EFFECT)?;
        if has(effect) && !copy_effect(flag(&guard, effect)) {
            return Ok(None);
        }
        let raw = bytes(&guard, FILES, MAX_DROP)?;
        drop(guard);
        let paths = parse_drop(&raw)?;
        for path in &paths {
            validate(path)?;
        }
        return Ok(Some(Content::Files(paths)));
    }
    if has(TEXT) {
        let raw = bytes(&guard, TEXT, 2 * MAX_TEXT + 64)?;
        drop(guard);
        let text = decode_text(&raw)?;
        return Ok((!text.is_empty()).then_some(Content::Text(text)));
    }
    Ok(None)
}

// Own uncommitted movable memory; after SetClipboardData succeeds ownership
// belongs to the OS, not the application.
struct Block(HGLOBAL);
impl Block {
    fn new(b: &[u8]) -> Result<Self> {
        unsafe {
            let h = GlobalAlloc(GHND, b.len());
            ensure!(!h.is_null(), "无法分配剪贴板内存");
            let block = Self(h);
            let p = GlobalLock(h);
            ensure!(!p.is_null(), "无法写入剪贴板内存");
            std::ptr::copy_nonoverlapping(b.as_ptr(), p.cast::<u8>(), b.len());
            GlobalUnlock(h);
            Ok(block)
        }
    }
    fn publish(self, _guard: &Open, format: u32) -> Result<()> {
        ensure!(
            !unsafe { SetClipboardData(format, self.0) }.is_null(),
            "无法写入剪贴板"
        );
        std::mem::forget(self);
        Ok(())
    }
}
impl Drop for Block {
    fn drop(&mut self) {
        unsafe {
            GlobalFree(self.0);
        }
    }
}

pub fn put(data: &Content) -> Result<u32> {
    let (kind, bytes) = match data {
        Content::Text(s) => {
            ensure!(
                !s.is_empty() && s.len() <= MAX_TEXT && !s.contains('\0'),
                "共享文字长度或格式不正确"
            );
            (TEXT, wide_bytes(s))
        }
        Content::Files(paths) => (FILES, encode_drop(paths)?),
    };
    // Allocate everything before replacing the user's clipboard.
    let payload = Block::new(&bytes)?;
    let exclude = registered(EXCLUDE)?;
    let marker = Block::new(&1u32.to_le_bytes())?;
    let effect = if kind == FILES {
        Some((
            registered(EFFECT)?,
            Block::new(&DROPEFFECT_COPY.to_le_bytes())?,
        ))
    } else {
        None
    };
    let guard = Open::acquire(true)?;
    ensure!(unsafe { EmptyClipboard() } != 0, "剪贴板无法更新");
    marker.publish(&guard, exclude)?;
    if let Some((id, b)) = effect {
        b.publish(&guard, id)?;
    }
    payload.publish(&guard, kind)?;
    Ok(sequence())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn filter_sensitive_formats_and_cut() {
        assert!(private_format("KeePassRD_ClipboardGroup"));
        assert!(private_format("application/x-kde-passwordManagerHint"));
        assert!(!private_format("Preferred DropEffect"));
        assert!(copy_effect(Some(1)));
        assert!(copy_effect(Some(5)));
        for v in [None, Some(2), Some(3), Some(4), Some(7)] {
            assert!(!copy_effect(v));
        }
    }
    #[test]
    fn text_boundary_and_utf16() {
        assert_eq!(decode_text(&wide_bytes("你好🌿")).unwrap(), "你好🌿");
        assert!(decode_text(&wide_bytes(&"x".repeat(MAX_TEXT))).is_ok());
        assert!(decode_text(&wide_bytes(&"x".repeat(MAX_TEXT + 1))).is_err());
        assert!(decode_text(&[65, 0]).is_err());
        assert!(decode_text(&[0, 216, 0, 0]).is_err());
    }
    #[test]
    fn reject_remote_and_ambiguous_names() {
        for s in [
            r"\\host\share\p",
            r"\\?\C:\p",
            r"\\.\dev",
            r"C:rel",
            r"C:\p\..\a",
            r"C:\a:stream",
            r"C:\con.txt",
            r"C:\dir\NUL ",
            r"C:\dir/p",
            r"C:\a\\b",
        ] {
            assert!(local_syntax(s).is_err(), "{s}");
        }
        local_syntax(r"D:\文档\测试.txt").unwrap();
    }
    #[test]
    fn bounded_drop_parser() {
        let mut b = vec![0; HEADER];
        b[0] = 20;
        b[16] = 1;
        b.extend(wide_bytes(r"C:\a.txt"));
        b.extend(wide_bytes(r"D:\b.txt"));
        assert!(parse_drop(&b).is_err());
        b.extend([0, 0]);
        assert_eq!(parse_drop(&b).unwrap().len(), 2);
        b[0] = 21;
        assert!(parse_drop(&b).is_err());
        b[0] = 20;
        b[16] = 0;
        assert!(parse_drop(&b).is_err());
        b[16] = 1;
        b.truncate(HEADER);
        for _ in 0..65 {
            b.extend(wide_bytes(r"C:\a.txt"));
        }
        b.extend([0, 0]);
        assert!(parse_drop(&b).is_err());
    }
}
