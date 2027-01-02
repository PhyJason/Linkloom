//! Per-user startup registration and native notification-area icon.
use anyhow::{ensure, Result};
use std::{ffi::OsStr, os::windows::ffi::OsStrExt, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, HWND, LPARAM, LRESULT, POINT, WPARAM},
    System::{LibraryLoader::GetModuleHandleW, Registry::*},
    UI::{Shell::*, WindowsAndMessaging::*},
};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
// Preserve existing startup preferences across the display-name change.
const STARTUP_VALUE: &str = "AISlope";
const MESSAGE: u32 = WM_APP + 71;
fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain(Some(0)).collect()
}
fn startup_command() -> Result<Vec<u16>> {
    let mut value = std::ffi::OsString::from("\"");
    value.push(std::env::current_exe()?.as_os_str());
    value.push("\" --tray");
    Ok(wide(value))
}
pub fn autostart() -> bool {
    let Ok(expected) = startup_command() else {return false};
    let mut actual = vec![0u16; expected.len()];
    let mut bytes = (actual.len()*2) as u32;
    let ret = unsafe { RegGetValueW(HKEY_CURRENT_USER, wide(RUN).as_ptr(), wide(STARTUP_VALUE).as_ptr(),
        RRF_RT_REG_SZ, null_mut(), actual.as_mut_ptr().cast(), &mut bytes) };
    ret == ERROR_SUCCESS && bytes as usize == expected.len()*2 && actual == expected
}
pub fn set_autostart(on: bool) -> Result<()> {
    let command = if on { Some(startup_command()?) } else { None };
    let subkey = wide(RUN);
    let name = wide(STARTUP_VALUE);
    let mut key = null_mut();
    let result = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_SET_VALUE, &mut key) };
    if !on && result == ERROR_FILE_NOT_FOUND { return Ok(()); }
    ensure!(result == ERROR_SUCCESS, "无法打开当前用户的开机自启设置（{result}）");
    let result = unsafe {
        let result = if let Some(command) = command {
            RegSetValueExW(key, name.as_ptr(), 0, REG_SZ, command.as_ptr().cast(), (command.len()*2) as u32)
        } else {
            RegDeleteValueW(key, name.as_ptr())
        };
        RegCloseKey(key);
        result
    };
    ensure!(result == ERROR_SUCCESS || !on && result == ERROR_FILE_NOT_FOUND,
        "无法更新开机自启（{result}）");
    Ok(())
}

#[derive(Copy, Clone)]
pub enum Action { Open, Exit }
struct State {
    notify: NOTIFYICONDATAW,
    taskbar_created: u32,
    dispatch: Box<dyn Fn(Action)>,
}

pub struct Tray { hwnd: HWND, state: Box<State> }
impl Tray {
    pub fn attach(hwnd: HWND, dispatch: impl Fn(Action) + 'static) -> Result<Self> {
        let mut state = Box::new(State {
            notify: NOTIFYICONDATAW::default(),
            taskbar_created: unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) },
            dispatch: Box::new(dispatch),
        });
        state.notify.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        state.notify.hWnd = hwnd;
        state.notify.uID = 1;
        state.notify.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        state.notify.uCallbackMessage = MESSAGE;
        let tip = wide("连屿");
        state.notify.szTip[..tip.len()].copy_from_slice(&tip);
        state.notify.hIcon = unsafe { LoadIconW(GetModuleHandleW(std::ptr::null()), 1usize as _) };
        if state.notify.hIcon.is_null() {
            state.notify.hIcon = unsafe { LoadIconW(null_mut(), IDI_APPLICATION) };
        }
        let tray = Self { hwnd, state };
        unsafe {
            ensure!(SetWindowSubclass(hwnd, Some(tray_proc), 1, (&*tray.state as *const State) as usize)!=0,
                "无法注册系统托盘事件");
            ensure!(Shell_NotifyIconW(NIM_ADD, &tray.state.notify)!=0,"无法创建系统托盘图标");
        }
        Ok(tray)
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            RemoveWindowSubclass(self.hwnd, Some(tray_proc), 1);
            Shell_NotifyIconW(NIM_DELETE, &self.state.notify);
        }
    }
}

unsafe extern "system" fn tray_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, data: usize) -> LRESULT {
    let tray = &*(data as *const State);
    if msg == tray.taskbar_created && msg != 0 {
        Shell_NotifyIconW(NIM_ADD, &tray.notify);
    }
    if msg == MESSAGE {
        match lp as u32 {
            WM_LBUTTONDOWN => (tray.dispatch)(Action::Open),
            WM_RBUTTONUP => {
                let menu = CreatePopupMenu();
                if !menu.is_null() {
                    AppendMenuW(menu, MF_STRING, 1, wide("打开连屿").as_ptr());
                    AppendMenuW(menu, MF_STRING, 2, wide("退出连屿").as_ptr());
                    let mut cursor = POINT::default();
                    if GetCursorPos(&mut cursor)!=0 {
                        SetForegroundWindow(hwnd);
                        let chosen = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
                            cursor.x, cursor.y, 0, hwnd, std::ptr::null());
                        match chosen {
                            1 => (tray.dispatch)(Action::Open),
                            2 => (tray.dispatch)(Action::Exit),
                            _ => (),
                        }
                        PostMessageW(hwnd, WM_NULL, 0, 0);
                    }
                    DestroyMenu(menu);
                }
            }
            _ => (),
        }
        return 0;
    }
    DefSubclassProc(hwnd, msg, wp, lp)
}
