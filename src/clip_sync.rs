//! Per-session clipboard permissions. No clipboard content is sampled on activation.
use crate::{
    files::Item,
    model::*,
    wire::{Msg, Wire},
};
use anyhow::{ensure, Result};
use std::path::PathBuf;

pub const LIMIT: u64 = 1024 * 1024 * 1024;
pub fn can_auto_accept(items: &[Item]) -> bool {
    // Executable and shell-integrated formats require the normal visible approval.
    items.iter().all(|i| {
        let lower = i.name.to_ascii_lowercase();
        !lower.starts_with('.')
            && !matches!(lower.as_str(), "desktop.ini" | "autorun.inf" | "thumbs.db")
            && !matches!(
                lower.rsplit('.').next().unwrap_or(""),
                "exe"
                    | "dll"
                    | "lnk"
                    | "cmd"
                    | "bat"
                    | "com"
                    | "msi"
                    | "scr"
                    | "reg"
                    | "ps1"
                    | "vbs"
                    | "js"
                    | "jse"
                    | "hta"
                    | "url"
                    | "scf"
                    | "cpl"
                    | "pif"
                    | "wsf"
                    | "wsh"
                    | "msp"
                    | "msc"
                    | "library-ms"
                    | "search-ms"
            )
    })
}
#[cfg(all(windows, not(test)))]
pub fn watch(app: Shared, epoch: u32, mut last: u32) {
    use crate::clipboard;
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_millis(70));
        let active = |m: &Model| {
            m.clip.enabled
                && m.clip_epoch == epoch
                && m.link.phase == "ready"
                && !m.link.cancel.load(std::sync::atomic::Ordering::Acquire)
        };
        let seq = {
            let m = app.lock().unwrap();
            if !active(&m) {
                break;
            }
            let seq = clipboard::sequence();
            if seq == 0 || seq == last {
                continue;
            }
            last = seq;
            if seq == m.ignore_sequence {
                continue;
            }
            seq
        };
        let result = clipboard::read();
        let mut m = app.lock().unwrap();
        if !active(&m) {
            break;
        }
        if clipboard::sequence() != seq || seq == m.ignore_sequence {
            continue;
        }
        match result {
            Ok(Some(content)) => {
                if m.command(Cmd::Copied(epoch, content)).is_err() {
                    m.note("剪贴板忙，请重新复制");
                }
            }
            Err(e) => m.note(e.to_string()),
            _ => {}
        }
    });
}
pub fn permissions(app: &Shared, w: &Wire, local: bool, on: bool) -> Result<bool> {
    let mut m = app.lock().unwrap();
    if local {
        w.send(Msg::Clip(on))?;
        m.clip.local = on;
        m.clip.opted_out = !on;
    } else {
        m.clip.remote = on;
        if on && m.link.trusted && !m.clip.local && !m.clip.opted_out {
            w.send(Msg::Clip(true))?;
            m.clip.local = true;
        }
    }
    let enabled = m.clip.local && m.clip.remote;
    if enabled != m.clip.enabled {
        m.clip.enabled = enabled;
        m.clip_epoch = m.clip_epoch.wrapping_add(1);
        if enabled {
            #[cfg(all(windows, not(test)))]
            watch(app.clone(), m.clip_epoch, crate::clipboard::sequence());
            m.note("剪贴板共享已开启 · 从下次复制开始");
        } else {
            #[cfg(target_os = "android")]
            m.clip.inbox.clear();
            m.note("剪贴板共享已关闭");
        }
    } else if on && !enabled {
        m.note(if local {
            "等待对方也开启剪贴板"
        } else {
            "对方已开启剪贴板，需双方同意才会同步"
        });
    }
    Ok(enabled)
}
pub fn send_text(w: &Wire, s: String) -> Result<()> {
    ensure!(valid_text(&s), "仅支持 16 KiB 以内的纯文本");
    w.send(Msg::Text(s))
}
fn valid_text(s: &str) -> bool {
    !s.is_empty()
        && !s.contains('\0')
        && s.len() <= 16384
        && serde_json::to_vec(s).is_ok_and(|v| v.len() < 65000)
}
pub fn received_text(app: &Shared, s: String) {
    let mut m = app.lock().unwrap();
    if !m.clip.enabled || !valid_text(&s) {
        return;
    }
    #[cfg(target_os = "android")]
    {
        m.clip.serial += 1;
        m.clip.inbox = s;
        m.note("有新文字，请在前台点复制");
    }
    #[cfg(all(windows, not(test)))]
    match crate::clipboard::put(&crate::clipboard::Content::Text(s)) {
        Ok(seq) => {
            m.ignore_sequence = seq;
            m.note("文字已同步，可按 Ctrl+V");
        }
        Err(e) => m.note(e.to_string()),
    }
    #[cfg(all(windows, test))]
    {
        m.note(format!("模拟剪贴板: {s}"));
    }
}
#[cfg(windows)]
pub fn place(m: &mut Model, paths: Vec<PathBuf>) -> Result<()> {
    ensure!(!paths.is_empty(), "还没有完整接收的文件");
    #[cfg(not(test))]
    {
        m.ignore_sequence = crate::clipboard::put(&crate::clipboard::Content::Files(paths))?;
    }
    m.note("文件已就绪 · 在目标位置按 Ctrl+V");
    Ok(())
}
pub fn received_files(app: &Shared, paths: Vec<PathBuf>, auto: bool, initial: u32) {
    let mut m = app.lock().unwrap();
    m.last_files = paths;
    if auto && m.clip.enabled {
        #[cfg(windows)]
        {
            if sequence() != initial {
                m.note("本机剪贴板已更新，文件已保存，可手动复制");
                return;
            }
            let paths = m.last_files.clone();
            if let Err(e) = place(&mut m, paths) {
                m.note(format!("文件已保存，写入剪贴板失败：{e}"));
            }
        }
        #[cfg(target_os = "android")]
        let _ = initial;
    }
}
pub fn sequence() -> u32 {
    #[cfg(all(windows, not(test)))]
    {
        crate::clipboard::sequence()
    }
    #[cfg(any(test, target_os = "android"))]
    {
        0
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn checks_text_and_filenames() {
        assert!(!valid_text("bad\0text"));
        assert!(!valid_text(&"x".repeat(16385)));
        assert!(valid_text("中文\nテスト"));
        for name in ["Desktop.ini", "hello.doc.LNK", "start.CmD", "evil.EXE"] {
            assert!(!can_auto_accept(&[Item {
                name: name.into(),
                size: 0
            }]));
        }
    }
}
