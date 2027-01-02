//! One in-memory frame of the locally selected display. The session owns the visible,
//! consented share, its lifetime and its frame rate. No desktop is ever switched.
use anyhow::{bail, ensure, Result};
use jpeg_encoder::{ColorType, Encoder};
use serde::Serialize;
use std::{mem::size_of, ptr::null_mut};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::{HANDLE, POINT, RECT},
        Graphics::Gdi::*,
        System::{RemoteDesktop::*, StationsAndDesktops::*, Threading::GetCurrentThreadId},
        UI::{
            HiDpi::{
                SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT,
                DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
            },
            WindowsAndMessaging::{
                GetPhysicalCursorPos, GetSystemMetrics, MONITORINFOF_PRIMARY, SM_CMONITORS,
                SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
            },
        },
    },
};
use zeroize::Zeroizing;

use crate::video::{Frame, Quality, Resolution, MAX_FRAME};

fn named(handle: HANDLE, expected: &str) -> bool {
    let mut name = [0u16; 64];
    let ok = unsafe {
        !handle.is_null()
            && GetUserObjectInformationW(
                handle,
                UOI_NAME,
                name.as_mut_ptr().cast(),
                size_of::<[u16; 64]>() as u32,
                null_mut(),
            ) != 0
    };
    ok && name
        .iter()
        .position(|u| *u == 0)
        .is_some_and(|len| String::from_utf16_lossy(&name[..len]).eq_ignore_ascii_case(expected))
}

fn unlocked() -> bool {
    let mut buffer = null_mut();
    let mut len = 0;
    unsafe {
        if WTSQuerySessionInformationW(
            WTS_CURRENT_SERVER_HANDLE,
            WTS_CURRENT_SESSION,
            WTSSessionInfoEx,
            &mut buffer,
            &mut len,
        ) == 0
            || buffer.is_null()
        {
            return false;
        }
        let active = if len as usize >= size_of::<WTSINFOEXW>() {
            let info = buffer.cast::<WTSINFOEXW>().read_unaligned();
            info.Level == 1
                && info.Data.WTSInfoExLevel1.SessionState == WTSActive
                && info.Data.WTSInfoExLevel1.SessionFlags == WTS_SESSIONSTATE_UNLOCK as i32
        } else {
            false
        };
        WTSFreeMemory(buffer.cast());
        active
    }
}

// Require the calling thread's ordinary desktop to be the current input
// desktop. Do not attempt to open Winlogon or attach to a different desktop.
pub(crate) fn require_desktop() -> Result<()> {
    let mut input = 0i32;
    let ordinary = unsafe {
        let desktop = GetThreadDesktop(GetCurrentThreadId());
        named(GetProcessWindowStation(), "WinSta0")
            && named(desktop, "Default")
            && GetUserObjectInformationW(
                desktop,
                UOI_IO,
                (&mut input as *mut i32).cast(),
                size_of::<i32>() as u32,
                null_mut(),
            ) != 0
            && input != 0
    };
    ensure!(ordinary && unlocked(), "仅可共享当前已解锁的普通桌面");
    ensure!(
        unsafe { GetSystemMetrics(SM_CMONITORS) } > 0,
        "没有可共享的显示器"
    );
    Ok(())
}

struct Dpi(DPI_AWARENESS_CONTEXT);
impl Dpi {
    fn physical() -> Result<Self> {
        let old =
            unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        ensure!(!old.is_null(), "无法读取显示器物理坐标");
        Ok(Self(old))
    }
}
impl Drop for Dpi {
    fn drop(&mut self) {
        unsafe {
            SetThreadDpiAwarenessContext(self.0);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Rect {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

impl Rect {
    fn new(x: i32, y: i32, width: i32, height: i32) -> Option<Self> {
        // The virtual desktop fits signed 16-bit screen coordinates on
        // Windows; reject nonsensical lengths before scaling or capture.
        (width > 0
            && height > 0
            && x.checked_add(width).is_some()
            && y.checked_add(height).is_some())
        .then_some(Self {
            x,
            y,
            width,
            height,
        })
    }

    fn contains(self, p: POINT) -> bool {
        (self.x..self.x + self.width).contains(&p.x)
            && (self.y..self.y + self.height).contains(&p.y)
    }

    fn point(self, x: u16, y: u16) -> POINT {
        let pixel = |position: u16, length: i32| -> i32 {
            ((i64::from(position) * i64::from(length - 1) + 32767) / 65535) as i32
        };
        POINT {
            x: self.x + pixel(x, self.width),
            y: self.y + pixel(y, self.height),
        }
    }

    fn cursor(self, point: POINT) -> (u16, u16) {
        (
            coordinate(point.x.saturating_sub(self.x), self.width),
            coordinate(point.y.saturating_sub(self.y), self.height),
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Monitor {
    handle: usize,
    device: [u16; 32],
    rect: Rect,
    primary: bool,
}

impl Monitor {
    fn by_handle(handle: HMONITOR) -> Option<Self> {
        let mut d = MONITORINFOEXW::default();
        d.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if handle.is_null()
            || unsafe { GetMonitorInfoW(handle, &mut d.monitorInfo) } == 0
            || d.szDevice[0] == 0
            || !d.szDevice.contains(&0)
        {
            return None;
        }
        let RECT {
            left,
            top,
            right,
            bottom,
        } = d.monitorInfo.rcMonitor;
        let rect = Rect::new(
            left,
            top,
            right.checked_sub(left)?,
            bottom.checked_sub(top)?,
        )?;
        Some(Self {
            handle: handle as usize,
            device: d.szDevice,
            rect,
            primary: d.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
        })
    }

    fn device_name(&self) -> String {
        String::from_utf16_lossy(
            &self.device[..self
                .device
                .iter()
                .position(|ch| *ch == 0)
                .unwrap_or(self.device.len())],
        )
    }

    fn id(&self) -> String {
        let r = self.rect;
        format!(
            "{}:{:x}:{}:{}:{}:{}",
            self.device_name(),
            self.handle,
            r.x,
            r.y,
            r.width,
            r.height
        )
    }
}

#[cfg(not(test))]
unsafe extern "system" fn collect(
    handle: HMONITOR,
    _: HDC,
    _: *mut RECT,
    data: isize,
) -> windows_sys::core::BOOL {
    let monitors = unsafe { &mut *(data as *mut Vec<Monitor>) };
    if let Some(monitor) = Monitor::by_handle(handle) {
        monitors.push(monitor);
    }
    1
}

#[cfg(test)]
fn synthetic_monitors() -> Vec<Monitor> {
    [
        (1, 0, 0, 1920, 1080, true),
        (2, -1280, -400, 1280, 1024, false),
    ]
    .into_iter()
    .map(|(handle, x, y, width, height, primary)| {
        let mut device = [0; 32];
        for (ch, slot) in format!("DISPLAY{handle}").encode_utf16().zip(&mut device) {
            *slot = ch;
        }
        Monitor {
            handle,
            device,
            rect: Rect::new(x, y, width, height).unwrap(),
            primary,
        }
    })
    .collect()
}

fn monitors() -> Result<Vec<Monitor>> {
    #[cfg(test)]
    return Ok(synthetic_monitors());
    #[cfg(not(test))]
    {
        let _dpi = Dpi::physical()?;
        let mut monitors = Vec::<Monitor>::new();
        ensure!(
            unsafe {
                EnumDisplayMonitors(
                    null_mut(),
                    null_mut(),
                    Some(collect),
                    (&mut monitors as *mut Vec<Monitor>) as isize,
                )
            } != 0,
            "无法列出本机显示器"
        );
        monitors.sort_unstable_by_key(|m| (!m.primary, m.rect.x, m.rect.y, m.handle));
        Ok(monitors)
    }
}

#[derive(Serialize, PartialEq, Eq)]
pub struct MonitorChoice {
    pub id: String,
    pub label: String,
    pub primary: bool,
}

pub fn choices() -> Vec<MonitorChoice> {
    monitors()
        .unwrap_or_default()
        .into_iter()
        .enumerate()
        .map(|(i, m)| MonitorChoice {
            id: m.id(),
            label: format!(
                "显示器 {}{} · {} × {}",
                i + 1,
                if m.primary { "（主）" } else { "" },
                m.rect.width,
                m.rect.height
            ),
            primary: m.primary,
        })
        .collect()
}

fn virtual_rect() -> Result<Rect> {
    unsafe {
        Rect::new(
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    }
    .ok_or_else(|| anyhow::anyhow!("无法读取虚拟桌面坐标"))
}

// Freeze the monitor at consent time. A lost/moved display doesn't silently
// switch remote viewing or input to another display.
#[derive(Clone, Debug)]
pub struct Target {
    monitor: Monitor,
    desktop: Rect,
}

impl Target {
    pub fn id(&self) -> String {
        self.monitor.id()
    }

    pub fn resolve(id: &str) -> Result<Self> {
        if !cfg!(test) {
            require_desktop()?;
        }
        let monitor = monitors()?
            .into_iter()
            .find(|m| {
                if id.is_empty() {
                    m.primary
                } else {
                    m.id() == id
                }
            })
            .ok_or_else(|| anyhow::anyhow!("选定显示器已断开或位置已变化，请在本机重新选择"))?;
        let desktop = if cfg!(test) {
            Rect::new(-1280, -400, 3200, 1480).unwrap()
        } else {
            let _dpi = Dpi::physical()?;
            virtual_rect()?
        };
        let r = monitor.rect;
        ensure!(
            desktop.contains(r.point(0, 0)) && desktop.contains(r.point(u16::MAX, u16::MAX)),
            "选定显示器不在当前虚拟桌面内，请重新选择"
        );
        let target = Self { monitor, desktop };
        target.validate()?;
        Ok(target)
    }

    pub fn validate(&self) -> Result<()> {
        if cfg!(test) {
            return Ok(());
        }
        require_desktop()?;
        let _dpi = Dpi::physical()?;
        ensure!(
            self.matches_configuration(
                Monitor::by_handle(self.monitor.handle as HMONITOR),
                virtual_rect()?
            ),
            "显示器已断开或布局已变化，请在本机重新选择"
        );
        Ok(())
    }

    fn matches_configuration(&self, monitor: Option<Monitor>, desktop: Rect) -> bool {
        monitor.as_ref() == Some(&self.monitor) && desktop == self.desktop
    }

    pub fn point(&self, x: u16, y: u16) -> POINT {
        self.monitor.rect.point(x, y)
    }

    pub fn contains(&self, point: POINT) -> bool {
        self.monitor.rect.contains(point)
    }
}

#[derive(Default)]
struct Surface {
    display: HDC,
    memory: HDC,
    dib: HBITMAP,
    previous: HGDIOBJ,
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            if !self.memory.is_null() {
                if !self.previous.is_null() {
                    SelectObject(self.memory, self.previous);
                }
                DeleteDC(self.memory);
            }
            if !self.dib.is_null() {
                DeleteObject(self.dib);
            }
            if !self.display.is_null() {
                DeleteDC(self.display);
            }
        }
    }
}

type Size = (i32, i32);
fn fit((width, height): Size, (mw, mh): Size) -> Size {
    let scale = (mw as f64 / width as f64)
        .min(mh as f64 / height as f64)
        .min(1.0);
    (
        (width as f64 * scale).round().max(1.0) as i32,
        (height as f64 * scale).round().max(1.0) as i32,
    )
}
fn coordinate(value: i32, extent: i32) -> u16 {
    let maximum = (extent - 1).max(1);
    ((value.clamp(0, maximum) as i64 * 65535 + maximum as i64 / 2) / maximum as i64) as u16
}
fn encode(bgra: &[u8], (w, h): Size, quality: u8) -> Result<Vec<u8>> {
    ensure!(
        (1..=1280).contains(&w) && (1..=800).contains(&h) && bgra.len() == (w * h * 4) as usize,
        "画面尺寸不正确"
    );
    let mut jpeg = Vec::new();
    Encoder::new(&mut jpeg, quality).encode(bgra, w as u16, h as u16, ColorType::Bgra)?;
    Ok(jpeg)
}

#[derive(Default)]
pub struct EncodeCache {
    quality: Quality,
    size: Size,
    fingerprint: Option<blake3::Hash>,
    jpeg: Zeroizing<Vec<u8>>,
    misses: u8,
    retry: u8,
}

impl EncodeCache {
    // Cursor location is separate from JPEG on the wire. A full-pixel
    // fingerprint avoids retaining a second raw screen buffer. Never reuse
    // the cache across shares, dimensions or quality changes.
    fn encode(&mut self, pixels: &[u8], size: Size) -> Result<Vec<u8>> {
        if self.retry != 0 {
            // Continuous motion: avoid retaining and comparing every frame.
            self.retry -= 1;
            return compress(pixels, size, self.quality);
        }
        let fingerprint = blake3::hash(pixels);
        if self.size == size && !self.jpeg.is_empty() {
            if self.fingerprint == Some(fingerprint) {
                self.misses = 0;
                return Ok(self.jpeg.to_vec());
            }
            self.misses += 1;
            if self.misses >= 3 {
                *self = Self {
                    quality: self.quality,
                    retry: 12,
                    ..Default::default()
                };
                return compress(pixels, size, self.quality);
            }
        } else {
            self.misses = 0;
        }
        let jpeg = compress(pixels, size, self.quality)?;
        self.fingerprint = Some(fingerprint);
        self.jpeg = Zeroizing::new(jpeg.clone());
        self.size = size;
        Ok(jpeg)
    }

    /// Capture exactly one frame. An error ends this share; do not request
    /// elevation or retry against any other desktop.
    #[cfg(test)]
    pub fn capture(&mut self, target: &Target, quality: Quality) -> Result<Frame> {
        self.capture_at(target, quality, Resolution::Auto)
    }

    pub fn capture_at(&mut self, target: &Target, quality: Quality, resolution: Resolution) -> Result<Frame> {
        // Even a static frame can need a different JPEG at the same size.
        if self.quality != quality {
            *self = Self {
                quality,
                ..Default::default()
            };
        }
        capture_frame(self, target, resolution)
    }
}

fn capture_frame(cache: &mut EncodeCache, target: &Target, resolution: Resolution) -> Result<Frame> {
    // Session integration tests must never sample the user's actual desktop.
    if cfg!(test) {
        return Ok(Frame::jpeg(cache.encode(&[0x68; 32 * 24 * 4], (32, 24))?, 123, 456));
    }
    let source = target.monitor.rect;
    let (width, height) = fit(
        (source.width, source.height),
        resolution.bounds(cache.quality, source.height > source.width),
    );
    let (jpeg, x, y) = capture_pixels(target, width, height, |pixels| cache.encode(pixels, (width, height)))?;
    Ok(Frame::jpeg(jpeg, x, y))
}

pub struct RawFrame {
    pub bgra: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub x: u16,
    pub y: u16,
}

#[cfg(test)]
pub fn h264_dimensions(_target: &Target, _quality: Quality, resolution: Resolution) -> Result<(u32, u32)> {
    Ok(if resolution == Resolution::R480 {
        (320, 180)
    } else {
        (320, 192)
    })
}

#[cfg(not(test))]
pub fn h264_dimensions(target: &Target, quality: Quality, resolution: Resolution) -> Result<(u32, u32)> {
    target.validate()?;
    let source = target.monitor.rect;
    let (w, h) = fit(
        (source.width, source.height),
        resolution.bounds(quality, source.height > source.width),
    );
    Ok(((w.clamp(128, 1920) & !1) as u32, (h.clamp(128, 1080) & !1) as u32))
}

#[cfg(test)]
pub fn capture_bgra(
    target: &Target,
    quality: Quality,
    resolution: Resolution,
    frame_index: u32,
) -> Result<RawFrame> {
    let (width, height) = h264_dimensions(target, quality, resolution)?;
    let (w, h) = (width as usize, height as usize);
    let mut bgra = vec![0u8; w * h * 4];
    let red_x = ((frame_index as usize) % 8) * 32;
    for y in 0..h {
        for x in 0..w {
            let (b, g, r) = if y < 60 && x >= red_x && x < red_x + 48 {
                (0u8, 0u8, 255u8)
            } else if y >= 120 && x < 64 {
                (0u8, 255u8, 0u8)
            } else if y >= 120 && x >= 256 {
                (255u8, 0u8, 0u8)
            } else {
                (32u8, 32u8, 32u8)
            };
            let i = (y * w + x) * 4;
            bgra[i] = b;
            bgra[i + 1] = g;
            bgra[i + 2] = r;
            bgra[i + 3] = 255;
        }
    }
    Ok(RawFrame {
        bgra,
        width,
        height,
        x: 123,
        y: 456,
    })
}

#[cfg(not(test))]
pub fn capture_bgra(
    target: &Target,
    quality: Quality,
    resolution: Resolution,
    _frame_index: u32,
) -> Result<RawFrame> {
    let (width, height) = h264_dimensions(target, quality, resolution)?;
    let (bgra, x, y) = capture_pixels(target, width as i32, height as i32, |pixels| Ok(pixels.to_vec()))?;
    Ok(RawFrame {
        bgra,
        width,
        height,
        x,
        y,
    })
}

fn capture_pixels<T>(
    target: &Target,
    width: i32,
    height: i32,
    consume: impl FnOnce(&[u8]) -> Result<T>,
) -> Result<(T, u16, u16)> {
    target.validate()?;
    let _dpi = Dpi::physical()?;
    let source = target.monitor.rect;
    // An explicit DISPLAY DC covers the virtual desktop. StretchBlt copies
    // only the frozen logical monitor rectangle, including negative offsets.
    let display = unsafe { CreateDCW(w!("DISPLAY"), null_mut(), null_mut(), null_mut()) };
    ensure!(!display.is_null(), "无法获取屏幕设备");
    let mut surface = Surface {
        display,
        ..Surface::default()
    };
    surface.memory = unsafe { CreateCompatibleDC(display) };
    ensure!(!surface.memory.is_null(), "无法创建设备上下文");
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = null_mut();
    let dc = surface.memory;
    unsafe {
        surface.dib = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut pixels, null_mut(), 0);
        ensure!(
            !surface.dib.is_null() && !pixels.is_null(),
            "无法创建画面缓冲区"
        );
        let previous = SelectObject(dc, surface.dib);
        ensure!(
            !previous.is_null() && previous as isize != -1,
            "无法选择画面缓冲区"
        );
        surface.previous = previous;
        ensure!(
            SetStretchBltMode(dc, HALFTONE) != 0 && SetBrushOrgEx(dc, 0, 0, null_mut()) != 0,
            "无法初始化缩放"
        );
        // BI_RGB is top-down BGRX here. Initialize even the unused X bytes.
        pixels
            .cast::<u8>()
            .write_bytes(0, (width * height * 4) as usize);
        ensure!(
            StretchBlt(
                dc,
                0,
                0,
                width,
                height,
                display,
                source.x,
                source.y,
                source.width,
                source.height,
                SRCCOPY
            ) != 0
                && GdiFlush() != 0,
            "无法读取所选显示器的画面"
        );
    }
    let mut cursor = POINT::default();
    ensure!(
        unsafe { GetPhysicalCursorPos(&mut cursor) } != 0,
        "无法读取指针位置"
    );
    // After GdiFlush the DIB is exclusively read until the surface drops.
    let pixels =
        unsafe { std::slice::from_raw_parts(pixels.cast::<u8>(), (width * height * 4) as usize) };
    let output = consume(pixels)?;
    drop(surface);
    target.validate()?;
    let (x, y) = source.cursor(cursor);
    Ok((output, x, y))
}

#[cfg(test)]
#[test]
fn explicit_resolution_bounds_preserve_aspect_ratio_without_upscaling() {
    let quality = Quality::Saver;
    assert_eq!(fit((3840, 2160), Resolution::R1080.bounds(quality, false)), (1920, 1080));
    assert_eq!(fit((1440, 2560), Resolution::R720.bounds(quality, true)), (720, 1280));
    assert_eq!(fit((600, 400), Resolution::R720.bounds(quality, false)), (600, 400));
    assert_eq!(fit((1280, 1024), Resolution::R480.bounds(quality, false)), (600, 480));
    assert_eq!(fit((3840, 2400), Resolution::Auto.bounds(quality, false)), (960, 600));
}

#[cfg(test)]
pub fn capture() -> Result<Frame> {
    EncodeCache::default().capture(&Target::resolve("")?, Quality::default())
}

fn compress(pixels: &[u8], size: Size, quality: Quality) -> Result<Vec<u8>> {
    let first = encode(pixels, size, quality.profile().jpeg)?;
    if first.len() <= MAX_FRAME {
        return Ok(first);
    }
    // Try balanced at full resolution before sacrificing detail in Sharp.
    if quality == Quality::Sharp {
        let balanced = encode(pixels, size, Quality::Balanced.profile().jpeg)?;
        if balanced.len() <= MAX_FRAME {
            return Ok(balanced);
        }
    }
    // Downsample the same frame; never take a second screen sample on retry.
    let (w, h) = fit(size, (960, 600));
    let mut small = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        let row = y * size.1 / h * size.0;
        for x in 0..w {
            let start = 4 * (row + x * size.0 / w) as usize;
            small.extend_from_slice(&pixels[start..start + 4]);
        }
    }
    for q in [58, 36, 20] {
        if q >= quality.profile().jpeg {
            continue;
        }
        let jpeg = encode(&small, (w, h), q)?;
        if jpeg.len() <= MAX_FRAME {
            return Ok(jpeg);
        }
    }
    bail!("编码后的画面超过 400 KiB")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn aspect_and_cursor() {
        assert_eq!(fit((3840, 2160), (1280, 800)), (1280, 720));
        assert_eq!(fit((1080, 1920), (1280, 800)), (450, 800));
        assert_eq!(fit((640, 480), (1280, 800)), (640, 480));
        assert_eq!(coordinate(-500, 100), 0);
        assert_eq!(coordinate(99, 100), 65535);
        assert_eq!(coordinate(1, 3), 32768);
    }

    #[test]
    fn profiles_fit_decoder_and_limit_noisy_frames() -> Result<()> {
        for (quality, size) in [
            (Quality::Saver, (960, 600)),
            (Quality::Balanced, (1280, 800)),
            (Quality::Sharp, (1280, 800)),
        ] {
            assert_eq!(fit((3840, 2400), quality.profile().max_size), size);
            let mut pixels = vec![0; (size.0 * size.1 * 4) as usize];
            let mut noise = 1u32;
            for p in pixels.as_chunks_mut::<4>().0 {
                noise ^= noise << 13;
                noise ^= noise >> 17;
                noise ^= noise << 5;
                p.copy_from_slice(&noise.to_le_bytes());
            }
            if quality == Quality::Sharp {
                assert!(encode(&pixels, size, quality.profile().jpeg)?.len() > MAX_FRAME);
            }
            let jpeg = compress(&pixels, size, quality)?;
            assert!(jpeg.len() <= MAX_FRAME);
        }
        Ok(())
    }

    #[test]
    fn resolved_physical_points_are_clipped_to_the_selected_monitor() {
        let choices = choices();
        assert_eq!(choices.len(), 2);
        assert!(choices[0].primary);
        let main = Target::resolve("").unwrap();
        assert!(main.monitor.primary);
        let secondary = Target::resolve(&choices[1].id).unwrap();
        assert!(!secondary.monitor.primary);
        let first = secondary.point(0, 0);
        let last = secondary.point(u16::MAX, u16::MAX);
        assert_eq!((first.x, first.y), (-1280, -400));
        assert_eq!((last.x, last.y), (-1, 623));
        let middle = secondary.point(32768, 32768);
        assert_eq!((middle.x, middle.y), (-640, 112));
        for p in [first, middle, last] {
            assert!(secondary.contains(p));
            let (x, y) = secondary.monitor.rect.cursor(p);
            let roundtrip = secondary.point(x, y);
            assert_eq!((roundtrip.x, roundtrip.y), (p.x, p.y));
        }
        assert!(!secondary.contains(main.point(0, 0)));
        assert!(Target::resolve("previous display").is_err());
    }

    #[test]
    fn monitor_identity_change_never_falls_back_to_another_display() {
        let m = Target::resolve(&choices()[1].id).unwrap();
        assert!(m.matches_configuration(Some(m.monitor.clone()), m.desktop));
        assert!(!m.matches_configuration(None, m.desktop));
        let mut replaced = m.monitor.clone();
        replaced.handle += 1;
        assert!(!m.matches_configuration(Some(replaced), m.desktop));
        let mut resized = m.monitor.clone();
        resized.rect.height += 1;
        assert!(!m.matches_configuration(Some(resized), m.desktop));
        assert!(!m.matches_configuration(
            Some(m.monitor.clone()),
            Rect {
                x: m.desktop.x + 1,
                ..m.desktop
            }
        ));
    }
    #[test]
    fn synthetic_colour_blocks_only() {
        let mut pixels = Vec::new();
        for _ in 0..48 {
            for color in [[240, 0, 0, 0], [0, 240, 0, 0], [0, 0, 240, 0]] {
                for _ in 0..24 {
                    pixels.extend_from_slice(&color);
                }
            }
        }
        let jpeg = compress(&pixels, (72, 48), Quality::default()).unwrap();
        assert!(jpeg.starts_with(&[0xff, 0xd8]) && jpeg.ends_with(&[0xff, 0xd9]));
        assert!(jpeg.len() <= MAX_FRAME);
        assert!(compress(&pixels, (71, 48), Quality::default()).is_err());
    }
    #[test]
    fn cached_frames_match_encoder_even_after_pixel_or_dimension_change() {
        let mut encoder = EncodeCache::default();
        let mut pixels = vec![120; 72 * 48 * 4];
        let expected = compress(&pixels, (72, 48), Quality::default()).unwrap();
        assert_eq!(encoder.encode(&pixels, (72, 48)).unwrap(), expected);
        assert_eq!(encoder.encode(&pixels, (72, 48)).unwrap(), expected);
        pixels[..256].fill(0);
        let changed = encoder.encode(&pixels, (72, 48)).unwrap();
        assert_eq!(
            changed,
            compress(&pixels, (72, 48), Quality::default()).unwrap()
        );
        assert_ne!(changed, expected);
        let rotated = encoder.encode(&pixels, (48, 72)).unwrap();
        assert_eq!(
            rotated,
            compress(&pixels, (48, 72), Quality::default()).unwrap()
        );
        assert_ne!(rotated, changed);
        assert!(encoder.encode(&pixels[..4], (48, 72)).is_err());
    }
    #[test]
    fn continuous_motion_bypasses_cache_and_then_recovers() {
        let mut encoder = EncodeCache {
            quality: Quality::Sharp,
            ..Default::default()
        };
        for color in 0..4 {
            encoder.encode(&[color; 64], (4, 4)).unwrap();
        }
        assert_eq!(encoder.retry, 12);
        assert_eq!(encoder.quality, Quality::Sharp);
        assert!(encoder.fingerprint.is_none());
        for left in (0..12).rev() {
            encoder.encode(&[55; 64], (4, 4)).unwrap();
            assert_eq!(encoder.retry, left);
        }
        let expected = encoder.encode(&[55; 64], (4, 4)).unwrap();
        assert!(encoder.fingerprint.is_some());
        assert_eq!(encoder.encode(&[55; 64], (4, 4)).unwrap(), expected);
    }
    #[test]
    #[ignore = "synthetic timing; run explicitly in release"]
    fn synthetic_encoder_benchmark() {
        use std::{hint::black_box, time::Instant};
        let size = (1280, 720);
        let mut a = vec![0; (size.0 * size.1 * 4) as usize];
        for (i, p) in a.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let x = i % size.0 as usize;
            let y = i / size.0 as usize;
            p.copy_from_slice(&[
                (x / 4 + y / 8) as u8,
                (x / 5 + y / 3) as u8,
                if (x / 43 + y / 29).is_multiple_of(2) {
                    168
                } else {
                    58
                },
                0,
            ]);
        }
        let mut b = a.clone();
        for p in b[0..1280 * 200 * 4].as_chunks_mut::<4>().0 {
            p[0] = p[0].wrapping_add(35);
        }
        let other_copy = a.clone();
        const FRAMES: usize = 120;
        let mut sample = EncodeCache::default();
        sample.encode(&a, size).unwrap();
        let retained = sample.jpeg.capacity() + size_of::<Option<blake3::Hash>>();
        let previous = sample.jpeg.len() + a.len();
        println!(
            "retained encoder cache payload (JPEG + raw frame or fingerprint): {previous} -> {retained} bytes ({:.2}x less)",
            previous as f64 / retained as f64
        );
        for (label, second) in [("identical", &other_copy), ("changing", &b)] {
            let mut baseline = vec![];
            let mut updated = vec![];
            for _ in 0..3 {
                let mut cache = EncodeCache::default();
                let mut base = 0.0;
                let mut next = 0.0;
                for i in 0..FRAMES {
                    let pixels = black_box(if i % 2 == 0 { &a } else { second });
                    let start = Instant::now();
                    black_box(compress(pixels, size, Quality::default()).unwrap());
                    base += start.elapsed().as_secs_f64();
                    let start = Instant::now();
                    black_box(cache.encode(pixels, size).unwrap());
                    next += start.elapsed().as_secs_f64();
                }
                baseline.push(base);
                updated.push(next);
            }
            baseline.sort_by(f64::total_cmp);
            updated.sort_by(f64::total_cmp);
            println!(
                "{label}: {:.3} -> {:.3} ms/frame ({:.2}x), median of 3 x {FRAMES}",
                baseline[1] * 1000.0 / FRAMES as f64,
                updated[1] * 1000.0 / FRAMES as f64,
                baseline[1] / updated[1]
            );
        }
    }
}
