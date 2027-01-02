//! One consented keyboard/mouse session. No hooks or background input capture.
use anyhow::{bail, ensure, Result};
use std::{
    mem::size_of,
    ptr::null_mut,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};
use crossbeam_channel::{Sender, TrySendError};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            HiDpi::GetDpiForWindow,
            Input::{Ime::ImmAssociateContext, KeyboardAndMouse::*},
            WindowsAndMessaging::*,
        },
    },
};

// Share the wire-only types and text validation with the Android controller.
#[path = "../android/native/src/input.rs"]
mod protocol;
pub use protocol::{Button, InputEvent};

// Reserve Esc and Windows keys locally. Never pass through arbitrary scan codes,
// Unicode packets, mouse flags or power/media controls from the wire.
fn allowed(vk: u16) -> bool {
    matches!(vk,
        VK_BACK | VK_TAB | VK_RETURN | VK_CAPITAL | VK_SPACE..=VK_DOWN |
        VK_INSERT | VK_DELETE | VK_0..=VK_9 | VK_A..=VK_Z |
        VK_NUMPAD0..=VK_F24 | VK_NUMLOCK | VK_SCROLL |
        VK_LSHIFT..=VK_RMENU | VK_OEM_1..=VK_OEM_3 |
        VK_OEM_4..=VK_OEM_8 | VK_OEM_102
    )
}

fn key_event(key: u16, flags: LPARAM, down: bool) -> Option<InputEvent> {
    let extended = flags & (1 << 24) != 0;
    let vk = match key {
        VK_SHIFT if (flags >> 16) & 255 == 0x36 => VK_RSHIFT,
        VK_SHIFT => VK_LSHIFT,
        VK_CONTROL if extended => VK_RCONTROL,
        VK_CONTROL => VK_LCONTROL,
        VK_MENU if extended => VK_RMENU,
        VK_MENU => VK_LMENU,
        _ => key,
    };
    allowed(vk).then_some(InputEvent::Key { vk, extended, down })
}

/// Only the emergency-stop key is polled outside the focused capture panel.
pub fn local_escape() -> bool {
    !cfg!(test) && unsafe { GetAsyncKeyState(VK_ESCAPE.into()) < 0 }
}

fn cursor() -> Result<POINT> {
    let mut pt = POINT::default();
    ensure!(
        unsafe { GetCursorPos(&mut pt) } != 0,
        "无法读取当前桌面的指针位置"
    );
    Ok(pt)
}

fn warp(pt: POINT) -> Result<()> {
    ensure!(
        unsafe { SetCursorPos(pt.x, pt.y) } != 0,
        "无法移动当前桌面的指针"
    );
    Ok(())
}

// Only dispatch messages for our own visible, focused window. Cursor restoration
// must also happen on partial setup, receiver disconnection and IO errors.
struct Panel {
    hwnd: HWND,
    origin: Option<POINT>,
}

impl Drop for Panel {
    fn drop(&mut self) {
        unsafe {
            if GetCapture() == self.hwnd {
                ReleaseCapture();
            }
            if let Some(origin) = self.origin {
                SetCursor(LoadCursorW(null_mut(), IDC_ARROW));
                let _ = warp(origin);
            }
            DestroyWindow(self.hwnd);
        }
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_KILLFOCUS | WM_CAPTURECHANGED | WM_CANCELMODE | WM_CLOSE => {
            PostMessageW(hwnd, WM_APP, 0, 0);
            0
        }
        WM_SETCURSOR => {
            SetCursor(if GetWindowLongPtrW(hwnd, GWLP_USERDATA) & 2 != 0 {
                LoadCursorW(null_mut(), IDC_ARROW)
            } else {
                null_mut()
            });
            1
        }
        WM_PAINT => {
            paint(hwnd);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

unsafe fn paint(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let dc = BeginPaint(hwnd, &mut ps);
    let mut bounds = RECT::default();
    GetClientRect(hwnd, &mut bounds);
    let scaled = |v: i32| v * bounds.bottom / 190;
    let brush = CreateSolidBrush(0xfbf7f5);
    FillRect(dc, &bounds, brush);
    DeleteObject(brush);
    SetBkMode(dc, TRANSPARENT as i32);
    let mut title = [0u16; 128];
    GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32);
    let flags = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
    let (status, hint) = if flags & 2 != 0 {
        (
            w!("连屿   /   点击此窗口开始控制"),
            w!("尚未转发键鼠  ·  按 Esc 取消"),
        )
    } else {
        (
            w!("连屿   /   键鼠共享中"),
            w!("移回相邻边缘或角落返回  ·  Esc 停止共享"),
        )
    };
    for (text, y, size, weight, color) in [
        (status, 39, 15, FW_SEMIBOLD, 0x727e00),
        (title.as_ptr(), 86, 25, FW_SEMIBOLD, 0x362c14),
        (hint, 141, 15, FW_NORMAL, 0x746455),
    ] {
        let font = CreateFontW(
            -scaled(size),
            0,
            0,
            0,
            weight as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET.into(),
            0,
            0,
            CLEARTYPE_QUALITY.into(),
            0,
            w!("Microsoft YaHei UI"),
        );
        let previous = SelectObject(dc, font);
        SetTextColor(dc, color);
        let mut row = RECT {
            left: scaled(18),
            right: bounds.right - scaled(18),
            top: scaled(y - 20),
            bottom: scaled(y + 20),
        };
        DrawTextW(
            dc,
            text,
            -1,
            &mut row,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
        );
        SelectObject(dc, previous);
        DeleteObject(font);
    }
    EndPaint(hwnd, &ps);
}

impl Panel {
    // Respect foreground-stealing prevention. If Windows declines activation,
    // require a deliberate click in the visible prompt; consume that click here.
    unsafe fn activate(&self, edge: bool, stop: &AtomicBool) -> Result<bool> {
        let hwnd = self.hwnd;
        ensure!(SetTimer(hwnd, 1, 25, None) != 0, "无法启动共享状态检查");
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        SetForegroundWindow(hwnd);
        if GetForegroundWindow() == hwnd {
            SetFocus(hwnd);
            if GetFocus() == hwnd {
                return Ok(true);
            }
        }
        ensure!(edge, "请在连屿窗口前台重试");
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        ensure!(
            SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, flags) != 0,
            "无法显示控制提示"
        );
        let mut msg = MSG::default();
        let mut clicked = false;
        while !stop.load(Ordering::Acquire) && !local_escape() {
            let ret = GetMessageW(&mut msg, null_mut(), 0, 0);
            ensure!(ret >= 0, "共享窗口消息异常");
            if ret == 0 || stop.load(Ordering::Acquire) {
                break;
            }
            if msg.hwnd == hwnd {
                match msg.message {
                    WM_CLOSE | WM_APP => break,
                    WM_KEYDOWN | WM_SYSKEYDOWN if msg.wParam as u16 == VK_ESCAPE => break,
                    WM_LBUTTONDOWN => clicked = true,
                    WM_LBUTTONUP if clicked && GetForegroundWindow() == hwnd => {
                        SetFocus(hwnd);
                        SetWindowPos(hwnd, HWND_NOTOPMOST, 0, 0, 0, 0, flags);
                        return Ok(GetFocus() == hwnd);
                    }
                    _ => (),
                }
            }
            DispatchMessageW(&msg);
        }
        Ok(false)
    }

    unsafe fn open(
        peer: &str,
        side: &str,
        edge: Option<POINT>,
        stop: &AtomicBool,
    ) -> Result<Option<(Self, POINT)>> {
        let active = GetForegroundWindow();
        let mut pid = 0;
        GetWindowThreadProcessId(active, &mut pid);
        ensure!(
            edge.is_some() || pid == std::process::id(),
            "请保持连屿窗口在前台，重新发起共享"
        );
        let class = WNDCLASSW {
            style: CS_DROPSHADOW,
            hInstance: GetModuleHandleW(std::ptr::null()),
            lpfnWndProc: Some(window_proc),
            lpszClassName: w!("Linkloom.SharingPanel"),
            ..Default::default()
        };
        ensure!(
            RegisterClassW(&class) != 0 || GetLastError() == ERROR_CLASS_ALREADY_EXISTS,
            "创建键鼠共享窗口失败"
        );
        let mut mon = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as _,
            ..Default::default()
        };
        let monitor = match edge {
            Some(pt) => MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST),
            None => MonitorFromWindow(active, MONITOR_DEFAULTTONEAREST),
        };
        ensure!(GetMonitorInfoW(monitor, &mut mon) != 0, "无法确定当前屏幕");
        let center = POINT {
            x: (mon.rcWork.left + mon.rcWork.right) / 2,
            y: (mon.rcWork.top + mon.rcWork.bottom) / 2,
        };
        let dpi = GetDpiForWindow(active).max(96) as i32;
        let scale = |v: i32| v * dpi / 96;
        let (width, height) = (scale(460), scale(190));
        let name: String = peer
            .chars()
            .filter(|c| c.is_alphanumeric() || " ._-".contains(*c))
            .take(40)
            .collect();
        let title: Vec<_> = format!("目标设备  {name}")
            .encode_utf16()
            .chain([0])
            .collect();
        let hwnd = CreateWindowExW(
            WS_EX_APPWINDOW,
            class.lpszClassName,
            title.as_ptr(),
            WS_POPUP,
            center.x - width / 2,
            center.y - height / 2,
            width,
            height,
            null_mut(),
            null_mut(),
            class.hInstance,
            std::ptr::null(),
        );
        ensure!(!hwnd.is_null(), "创建键鼠共享窗口失败");
        let mut panel = Self { hwnd, origin: None };
        ImmAssociateContext(hwnd, null_mut()); // input methods run on the receiver
        let direction = (side == "left") as isize;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, direction | 2);
        let region = CreateRoundRectRgn(0, 0, width + 1, height + 1, scale(32), scale(32));
        if !region.is_null() && SetWindowRgn(hwnd, region, 0) == 0 {
            DeleteObject(region);
        }
        if !panel.activate(edge.is_some(), stop)? || stop.load(Ordering::Acquire) || local_escape()
        {
            return Ok(None);
        }
        ensure!(
            GetForegroundWindow() == hwnd && GetFocus() == hwnd,
            "共享窗口已失去焦点"
        );
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, direction);
        InvalidateRect(hwnd, std::ptr::null(), 0);
        SetCapture(hwnd);
        ensure!(GetCapture() == hwnd, "鼠标正被其他窗口占用");
        panel.origin = Some(match edge {
            Some(pt) => pt,
            None => cursor()?,
        });
        SetCursor(null_mut());
        warp(center)?;
        UpdateWindow(hwnd);
        Ok(Some((panel, center)))
    }
}

/// Called on a dedicated thread *after* the peer accepts. Never block the message
/// pump on network IO; drop excess motion under pressure, fail closed for key-up.
pub fn capture(
    tx: Sender<InputEvent>,
    stop: Arc<AtomicBool>,
    peer: &str,
    side: &str,
) -> Result<()> {
    capture_impl(tx, stop, peer, side, false)
}

/// Call only for an approved edge-mode session. No background key capture.
pub fn capture_edge(
    tx: Sender<InputEvent>,
    stop: Arc<AtomicBool>,
    peer: &str,
    side: &str,
) -> Result<()> {
    capture_impl(tx, stop, peer, side, true)
}

fn bounds() -> Result<RECT> {
    let left = unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) };
    let right = left + unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) } - 1;
    let top = unsafe { GetSystemMetrics(SM_YVIRTUALSCREEN) };
    let bottom = top + unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) } - 1;
    ensure!(right - left > 72 && bottom - top > 72, "无法确定桌面边界");
    Ok(RECT {
        left,
        right,
        top,
        bottom,
    })
}
// A zero component leaves that axis unconstrained. Diagonal portals use
// the corner where both edges meet, never an entire adjacent side.
#[derive(Copy, Clone)]
struct Direction(i32, i32);
impl Direction {
    fn from_side(s: &str) -> Self {
        Self(
            if s.ends_with("left") {
                -1
            } else if s.ends_with("right") {
                1
            } else {
                0
            },
            if s.starts_with("top") {
                -1
            } else if s.starts_with("bottom") {
                1
            } else {
                0
            },
        )
    }
    fn opposite(self) -> Self {
        Self(-self.0, -self.1)
    }
    fn distance(self, r: RECT, p: POINT) -> i32 {
        let x = match self.0 {
            -1 => p.x - r.left,
            1 => r.right - p.x,
            _ => 0,
        };
        let y = match self.1 {
            -1 => p.y - r.top,
            1 => r.bottom - p.y,
            _ => 0,
        };
        if self.0 != 0 && self.1 != 0 {
            x.min(y).max(x.max(y) - 14)
        } else {
            x.max(y)
        }
    }
    fn inset(self, r: RECT, p: POINT) -> POINT {
        POINT {
            x: match self.0 {
                -1 => r.left + 35,
                1 => r.right - 35,
                _ => p.x,
            },
            y: match self.1 {
                -1 => r.top + 35,
                1 => r.bottom - 35,
                _ => p.y,
            },
        }
    }
    fn outward(self, r: RECT, p: POINT, dx: i16, dy: i16) -> bool {
        let x = (self.0 < 0 && p.x <= r.left && dx < 0) || (self.0 > 0 && p.x >= r.right && dx > 0);
        let y = (self.1 < 0 && p.y <= r.top && dy < 0) || (self.1 > 0 && p.y >= r.bottom && dy > 0);
        (x || y) && self.distance(r, p) <= 0
    }
}

#[derive(Default)]
struct Edge {
    armed: bool,
    since: Option<Instant>,
    approach: Option<(i32, Instant)>,
}
impl Edge {
    fn hit(&mut self, distance: i32, now: Instant) -> bool {
        if distance > 0 {
            if distance >= 6 {
                self.armed = true;
            }
            self.approach = Some((distance, now));
            self.since = None;
            return false;
        }
        // A pointer already parked there when approved must not activate.
        if !self.armed { return false; }
        // Measurable movement towards the edge is intent; no fixed dwell.
        // A slow nudge uses a short dwell, and old samples can't count as a push.
        if self.approach.take().is_some_and(|(previous, at)| {
            (8..=48).contains(&previous) && now.duration_since(at) <= Duration::from_millis(65)
        }) {
            return true;
        }
        now.duration_since(*self.since.get_or_insert(now)) >= Duration::from_millis(22)
    }
}

fn wait_edge(side: &str, stop: &AtomicBool) -> Result<Option<POINT>> {
    ensure!(crate::model::valid_side(side), "屏幕位置无效");
    let direction = Direction::from_side(side);
    let mut edge = Edge::default();
    while !stop.load(Ordering::Acquire) && !local_escape() {
        let rect = bounds()?;
        let pt = cursor()?;
        let distance = direction.distance(rect, pt);
        let dragging = [VK_LBUTTON, VK_MBUTTON, VK_RBUTTON]
            .iter()
            .any(|v| unsafe { GetAsyncKeyState((*v).into()) < 0 });
        if dragging {
            edge = Edge::default();
        } else if edge.hit(distance, Instant::now()) {
            // Restore just inside the local edge so the next session won't bounce back.
            return Ok(Some(direction.inset(rect, pt)));
        }
        thread::sleep(Duration::from_millis(if distance <= 32 && !dragging { 5 } else { 15 }));
    }
    Ok(None)
}

/// Merge adjacent motion already waiting in the queue, without delaying the
/// first sample. Direction changes and all non-motion input stay as barriers.
pub(crate) fn take_motion_batch(
    mut first: InputEvent,
    rx: &crossbeam_channel::Receiver<InputEvent>,
    pending: &mut Option<InputEvent>,
) -> InputEvent {
    let InputEvent::Move { ref mut dx, ref mut dy } = first else { return first; };
    for _ in 0..15 {
        let Ok(next) = rx.try_recv() else { break; };
        if let InputEvent::Move { dx: x, dy: y } = &next {
            let merge = |a: i16, b: i16| {
                let sum = i32::from(a) + i32::from(b);
                (a == 0 || b == 0 || a.signum() == b.signum())
                    .then_some(sum).filter(|n| (-4096..=4096).contains(n)).map(|n| n as i16)
            };
            if let (Some(x),Some(y)) = (merge(*dx,*x),merge(*dy,*y)) {
                (*dx,*dy)=(x,y);
                continue;
            }
        }
        *pending = Some(next);
        break;
    }
    first
}

fn capture_impl(
    tx: Sender<InputEvent>,
    stop: Arc<AtomicBool>,
    peer: &str,
    side: &str,
    edge: bool,
) -> Result<()> {
    struct Stop(Arc<AtomicBool>);
    impl Drop for Stop {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Release);
        }
    }
    let stop = Stop(stop);
    if stop.0.load(Ordering::Acquire) {
        return Ok(());
    }
    let origin = if edge {
        let Some(pt) = wait_edge(side, &stop.0)? else {
            return Ok(());
        };
        Some(pt)
    } else {
        None
    };
    let Some((panel, center)) = unsafe { Panel::open(peer, side, origin, &stop.0) }? else {
        return Ok(());
    };
    let hwnd = panel.hwnd;
    if tx.try_send(InputEvent::Begin).is_err() {
        return Ok(());
    }
    let mut msg = MSG::default();
    while !stop.0.load(Ordering::Acquire) {
        unsafe {
            let ret = GetMessageW(&mut msg, null_mut(), 0, 0);
            ensure!(ret >= 0, "共享窗口消息异常");
            if ret == 0
                || stop.0.load(Ordering::Acquire)
                || GetForegroundWindow() != hwnd
                || GetFocus() != hwnd
                || GetCapture() != hwnd
            {
                break;
            }
            if msg.hwnd != hwnd {
                DispatchMessageW(&msg);
                continue;
            }
        }
        let event = match msg.message {
            WM_CLOSE | WM_APP => break,
            WM_KEYDOWN | WM_KEYUP | WM_SYSKEYDOWN | WM_SYSKEYUP => {
                let vk = msg.wParam as u16;
                if vk == VK_ESCAPE {
                    break;
                }
                key_event(
                    vk,
                    msg.lParam,
                    matches!(msg.message, WM_KEYDOWN | WM_SYSKEYDOWN),
                )
            }
            WM_MOUSEMOVE => {
                let pt = cursor()?;
                if pt.x == center.x && pt.y == center.y {
                    continue;
                }
                warp(center)?;
                Some(InputEvent::Move {
                    dx: (pt.x - center.x).clamp(-4096, 4096) as i16,
                    dy: (pt.y - center.y).clamp(-4096, 4096) as i16,
                })
            }
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL => Some(InputEvent::Wheel {
                delta: (msg.wParam >> 16) as i16,
                horizontal: msg.message == WM_MOUSEHWHEEL,
            }),
            WM_LBUTTONDOWN | WM_LBUTTONUP | WM_MBUTTONDOWN | WM_MBUTTONUP | WM_RBUTTONDOWN
            | WM_RBUTTONUP => Some(InputEvent::Mouse {
                button: match msg.message {
                    WM_LBUTTONDOWN | WM_LBUTTONUP => Button::Left,
                    WM_RBUTTONDOWN | WM_RBUTTONUP => Button::Right,
                    _ => Button::Middle,
                },
                down: matches!(
                    msg.message,
                    WM_LBUTTONDOWN | WM_MBUTTONDOWN | WM_RBUTTONDOWN
                ),
            }),
            _ => {
                unsafe {
                    DispatchMessageW(&msg);
                }
                None
            }
        };
        if let Some(event) = event {
            match tx.try_send(event) {
                Ok(()) | Err(TrySendError::Full(InputEvent::Move { .. })) => (),
                Err(TrySendError::Disconnected(_)) => break,
                Err(TrySendError::Full(_)) => bail!("连接拥堵，已停止键鼠共享"),
            }
        }
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq)]
enum Held {
    Key(u16, bool),
    Mouse(Button),
}

fn mouse(flags: u32, dx: i32, dy: i32, data: u32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dwFlags: flags,
                dx,
                dy,
                mouseData: data,
                ..Default::default()
            },
        },
    }
}

fn inject(input: INPUT) -> Result<()> {
    if cfg!(test) {
        return Ok(());
    }
    ensure!(
        unsafe { SendInput(1, &input, size_of::<INPUT>() as _) } == 1,
        "Windows 拒绝输入，请退出受保护桌面或管理员窗口"
    );
    Ok(())
}

// Only text crosses the wire. Windows packets, including surrogate pairs, are
// generated locally; no virtual key, arbitrary flags or clipboard access.
fn unicode_packets(text: &str) -> Result<Vec<INPUT>> {
    ensure!(protocol::valid_unicode(text), "无效的远程输入文字");
    let mut packets = Vec::with_capacity(text.encode_utf16().count() * 2);
    for unit in text.encode_utf16() {
        for flags in [KEYEVENTF_UNICODE, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP] {
            packets.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wScan: unit,
                        dwFlags: flags,
                        ..Default::default()
                    },
                },
            });
        }
    }
    Ok(packets)
}

impl Held {
    fn input(self, down: bool) -> INPUT {
        match self {
            Self::Key(vk, extended) => {
                let flags = if extended { KEYEVENTF_EXTENDEDKEY } else { 0 };
                INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: vk,
                            dwFlags: if down { flags } else { flags | KEYEVENTF_KEYUP },
                            ..Default::default()
                        },
                    },
                }
            }
            Self::Mouse(button) => mouse(
                match (button, down) {
                    (Button::Left, true) => MOUSEEVENTF_LEFTDOWN,
                    (Button::Left, false) => MOUSEEVENTF_LEFTUP,
                    (Button::Middle, true) => MOUSEEVENTF_MIDDLEDOWN,
                    (Button::Middle, false) => MOUSEEVENTF_MIDDLEUP,
                    (Button::Right, true) => MOUSEEVENTF_RIGHTDOWN,
                    (Button::Right, false) => MOUSEEVENTF_RIGHTUP,
                },
                0,
                0,
                0,
            ),
        }
    }
}

/// side = the receiver's physical position relative to the sender.
pub struct Injector {
    back: Direction,
    mobile: bool,
    view: Option<crate::screen::Target>,
    crossed: bool,
    started: bool,
    held: Vec<Held>,
}

impl Injector {
    pub fn new(side: &str) -> Self {
        Self {
            back: Direction::from_side(side).opposite(),
            mobile: side == "mobile",
            view: None,
            crossed: false,
            started: false,
            held: Vec::new(),
        }
    }

    pub fn view(target: crate::screen::Target) -> Self {
        let mut view = Self::new("view");
        view.view = Some(target);
        view
    }

    pub fn crossed_back(&self) -> bool {
        self.crossed
    }

    fn press(&mut self, key: Held, down: bool) -> Result<()> {
        let idx = self.held.iter().position(|&k| k == key);
        if down {
            inject(key.input(true))?;
            if idx.is_none() {
                self.held.push(key);
            }
        } else if let Some(i) = idx {
            inject(key.input(false))?;
            self.held.remove(i);
        }
        Ok(())
    }

    /// False ends the session (local escape or move past returning edge).
    pub fn apply(&mut self, event: InputEvent) -> Result<bool> {
        if local_escape() {
            return Ok(false);
        }
        ensure!(
            self.started != matches!(event, InputEvent::Begin),
            "键鼠会话状态错误"
        );
        if let Some(screen) = self.view.as_ref() {
            // Guard the input path as well as the capture thread; stale
            // frames must not move the pointer on a replacement display.
            screen.validate()?;
            if !cfg!(test)
                && matches!(
                    &event,
                    InputEvent::Mouse { down: true, .. } | InputEvent::Wheel { .. }
                )
            {
                let mut at = POINT::default();
                ensure!(
                    unsafe { GetPhysicalCursorPos(&mut at) } != 0,
                    "无法读取当前桌面的指针位置"
                );
                if !screen.contains(at) {
                    // The local owner may have moved the pointer off the
                    // selected display. Ignore clicks until a new point.
                    return Ok(true);
                }
            }
        }
        match event {
            InputEvent::Begin => {
                if !self.mobile && self.view.is_none() {
                    warp(self.back.inset(bounds()?, cursor()?))?;
                }
                self.started = true;
            }
            InputEvent::Move { dx, dy } => {
                ensure!(self.view.is_none(), "远程桌面仅使用当前共享显示器的坐标");
                if !self.mobile && self.back.outward(bounds()?, cursor()?, dx, dy) {
                    self.crossed = true;
                    return Ok(false);
                }
                inject(mouse(
                    MOUSEEVENTF_MOVE,
                    dx.clamp(-4096, 4096).into(),
                    dy.clamp(-4096, 4096).into(),
                    0,
                ))?;
            }
            InputEvent::Click { x, y, button } => {
                let key = Held::Mouse(button);
                ensure!(!self.held.contains(&key), "请先松开鼠标按键");
                if !self.apply(InputEvent::Point { x, y })? {
                    return Ok(false);
                }
                self.press(key, true)?;
                self.press(key, false)?;
            }
            InputEvent::Point { x, y } => {
                let screen = self
                    .view
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("非远程桌面会话"))?;
                let pt = screen.point(x, y);
                // Use exact physical pixels. Virtual-desktop normalization
                // would round twice and could land on an adjacent monitor.
                if !cfg!(test) {
                    ensure!(
                        unsafe { SetPhysicalCursorPos(pt.x, pt.y) } != 0,
                        "无法移动所选显示器上的指针"
                    );
                }
            }
            InputEvent::Release => {
                while let Some(key) = self.held.pop() {
                    let _ = inject(key.input(false));
                }
            }
            InputEvent::Key { vk, extended, down } => {
                ensure!(allowed(vk), "按键不在支持范围内");
                self.press(Held::Key(vk, extended), down)?;
            }
            InputEvent::Unicode(text) => {
                // Session begin, unlocked desktop and display identity were
                // checked above. Never mix text with a held shortcut or drag.
                ensure!(self.view.is_some(), "仅远程桌面可输入文字");
                ensure!(self.held.is_empty(), "请先松开远程键鼠");
                let packets = unicode_packets(&text)?;
                if !cfg!(test) {
                    // One bounded batch avoids interleaving a surrogate pair.
                    let n = unsafe {
                        SendInput(
                            packets.len() as u32,
                            packets.as_ptr(),
                            size_of::<INPUT>() as _,
                        )
                    } as usize;
                    if n < packets.len() && n % 2 == 1 && crate::screen::require_desktop().is_ok() {
                        let _ = inject(packets[n]); // best effort key-up only
                    }
                    ensure!(n == packets.len(), "Windows 未能完成文字输入，已停止远控");
                }
            }
            InputEvent::Mouse { button, down } => self.press(Held::Mouse(button), down)?,
            InputEvent::Wheel { delta, horizontal } => {
                let flags = if horizontal {
                    MOUSEEVENTF_HWHEEL
                } else {
                    MOUSEEVENTF_WHEEL
                };
                inject(mouse(flags, 0, 0, delta.clamp(-1200, 1200) as i32 as u32))?;
            }
        }
        Ok(true)
    }
}

impl Drop for Injector {
    fn drop(&mut self) {
        if self.held.is_empty()
            || self.view.is_some() && !cfg!(test) && crate::screen::require_desktop().is_err()
        {
            return;
        }
        for &key in self.held.iter().rev() {
            let _ = inject(key.input(false));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edge_crosses_on_intent_but_not_when_parked_or_stale() {
        let mut edge = Edge::default();
        let t = Instant::now();
        let at = |ms| t + Duration::from_millis(ms);
        assert!(!edge.hit(0, t));
        assert!(!edge.hit(0, at(100)));
        assert!(!edge.hit(34, at(105)));
        assert!(edge.hit(0, at(110)), "an active push does not wait for dwell");
        let mut slow = Edge::default();
        assert!(!slow.hit(20, at(0)));
        assert!(!slow.hit(1, at(115)));
        assert!(!slow.hit(0, at(120)));
        assert!(!slow.hit(0, at(140)));
        assert!(slow.hit(0, at(142)), "slow entry uses only the short fallback dwell");
        let mut stale = Edge::default();
        assert!(!stale.hit(18, t));
        assert!(!stale.hit(0, at(400)), "a stale interior sample is not a fresh push");
    }

    #[test]
    fn mouse_batches_preserve_buttons_turns_and_normal_distance() {
        let (tx,rx) = crossbeam_channel::bounded(32);
        let mv=|dx,dy| InputEvent::Move{dx,dy};
        let click=InputEvent::Mouse{button:Button::Left,down:true};
        tx.send(mv(40,2)).unwrap();
        tx.send(click).unwrap();
        tx.send(mv(15,2)).unwrap();
        tx.send(mv(-7,2)).unwrap();
        let mut next = None;
        assert!(matches!(take_motion_batch(mv(10,5),&rx,&mut next),InputEvent::Move{dx:50,dy:7}));
        assert!(matches!(next.take(),Some(InputEvent::Mouse{down:true,..})));
        assert!(matches!(take_motion_batch(rx.recv().unwrap(),&rx,&mut next),InputEvent::Move{dx:15,dy:2}));
        assert!(matches!(next.take(),Some(InputEvent::Move{dx:-7,dy:2})));
        tx.send(mv(5,0)).unwrap();
        assert!(matches!(take_motion_batch(mv(4096,0),&rx,&mut next),InputEvent::Move{dx:4096,dy:0}));
        assert!(matches!(next,Some(InputEvent::Move{dx:5,dy:0})));
    }

    #[test]
    fn busy_motion_preserves_total_distance_with_fewer_messages() {
        let (tx,rx) = crossbeam_channel::bounded(256);
        for _ in 0..240 { tx.try_send(InputEvent::Move{dx:3,dy:1}).unwrap(); }
        let (mut messages,mut x,mut y)=(0,0,0);
        let mut next=None;
        while let Some(first)=next.take().or_else(||rx.try_recv().ok()){
            let InputEvent::Move{dx,dy}=take_motion_batch(first,&rx,&mut next) else {panic!("unexpected event")};
            x+=i32::from(dx);y+=i32::from(dy);messages+=1;
        }
        assert_eq!((x,y,messages),(720,240,15));
    }

    #[test]
    fn wire_format_is_bounded_and_strict() {
        let event = InputEvent::Move { dx: -13, dy: 18 };
        let wire = serde_json::to_string(&event).unwrap();
        assert!(matches!(
            serde_json::from_str::<InputEvent>(&wire),
            Ok(InputEvent::Move { dx: -13, dy: 18 })
        ));
        for invalid in [
            r#"{"move":{"dx":65536,"dy":10}}"#,
            r#"{"move":{"dx":1,"dy":1,"flags":7}}"#,
            r#"{"mouse":{"button":"x","down":true}}"#,
            r#"{"key":{"vk":99,"extended":false,"down":true,"scan":15}}"#,
        ] {
            assert!(serde_json::from_str::<InputEvent>(invalid).is_err());
        }
    }

    #[test]
    fn unicode_wire_bounds_and_surrogate_packets() {
        let event = InputEvent::Unicode("汉🦀".into());
        assert_eq!(
            serde_json::to_string(&event).unwrap(),
            r#"{"unicode":"汉🦀"}"#
        );
        let packets = unicode_packets("汉🦀").unwrap();
        assert_eq!(packets.len(), 6);
        for (pair, unit) in packets.as_chunks::<2>().0.iter().zip([0x6c49, 0xd83e, 0xdd80]) {
            for (event, flag) in pair.iter().zip([0, KEYEVENTF_KEYUP]) {
                assert_eq!(event.r#type, INPUT_KEYBOARD);
                let key = unsafe { event.Anonymous.ki };
                assert_eq!(
                    (key.wVk, key.wScan, key.dwFlags),
                    (0, unit, KEYEVENTF_UNICODE | flag)
                );
            }
        }
        let boundary = "🦀".repeat(128);
        let wire = serde_json::to_string(&InputEvent::Unicode(boundary.clone())).unwrap();
        assert!(matches!(serde_json::from_str(&wire), Ok(InputEvent::Unicode(s)) if s == boundary));
        assert_eq!(unicode_packets(&boundary).unwrap().len(), 512);
        for text in [
            "",
            "\0",
            "a\tb",
            "\r",
            "\n",
            "\u{85}",
            "\u{2028}",
            "\u{2029}",
            &format!("{boundary}x"),
        ] {
            let wire = serde_json::to_string(&InputEvent::Unicode(text.into())).unwrap();
            assert!(serde_json::from_str::<InputEvent>(&wire).is_err());
            assert!(unicode_packets(text).is_err());
        }
    }

    #[test]
    fn unicode_requires_started_view_and_released_inputs() {
        let text = || InputEvent::Unicode("测试".into());
        let mut mobile = Injector::new("mobile");
        assert!(mobile.apply(InputEvent::Begin).unwrap());
        assert!(mobile.apply(text()).is_err());
        let mut view = Injector::view(crate::screen::Target::resolve("").unwrap());
        assert!(view.apply(text()).is_err());
        assert!(view.apply(InputEvent::Begin).unwrap());
        assert!(view
            .apply(InputEvent::Key {
                vk: VK_LCONTROL,
                extended: false,
                down: true
            })
            .unwrap());
        assert!(view.apply(text()).is_err());
        assert!(view.apply(InputEvent::Release).unwrap());
        assert!(view.apply(text()).unwrap());
    }

    #[test]
    fn reserved_keys_never_cross_the_wire() {
        for vk in [
            VK_ESCAPE, VK_LWIN, VK_RWIN, VK_PACKET, VK_SLEEP, VK_LBUTTON, 0xffff,
        ] {
            assert!(!allowed(vk));
            assert!(key_event(vk, 0, true).is_none());
        }
        for vk in [VK_A, VK_8, VK_LEFT, VK_F1, VK_OEM_1] {
            assert!(allowed(vk));
        }
    }

    #[test]
    fn distinguish_right_modifiers_and_releases() {
        assert!(matches!(
            key_event(VK_CONTROL, 1 << 24, false),
            Some(InputEvent::Key {
                vk: VK_RCONTROL,
                extended: true,
                down: false
            })
        ));
        assert!(matches!(
            key_event(VK_SHIFT, 0x36 << 16, true),
            Some(InputEvent::Key { vk: VK_RSHIFT, .. })
        ));
        let keyup = Held::Key(VK_RCONTROL, true).input(false);
        assert_eq!(
            unsafe { keyup.Anonymous.ki.dwFlags },
            KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP
        );
    }

    #[test]
    fn return_only_outward_at_the_matching_edge() {
        let r = RECT {
            left: -1920,
            right: 1023,
            top: -400,
            bottom: 900,
        };
        for side in [
            "left",
            "right",
            "top",
            "bottom",
            "top-left",
            "top-right",
            "bottom-left",
            "bottom-right",
        ] {
            let d = Direction::from_side(side);
            let p = POINT {
                x: match d.0 {
                    -1 => r.left,
                    1 => r.right,
                    _ => 20,
                },
                y: match d.1 {
                    -1 => r.top,
                    1 => r.bottom,
                    _ => 12,
                },
            };
            assert_eq!(d.distance(r, p), 0);
            assert!(d.outward(r, p, d.0 as i16, d.1 as i16));
            assert!(!d.opposite().outward(r, p, d.0 as i16, d.1 as i16));
            assert!(d.distance(r, d.inset(r, p)) >= 30);
        }
        assert!(Direction::from_side("top-left").distance(r, POINT { x: 200, y: r.top }) > 0);
    }
}
