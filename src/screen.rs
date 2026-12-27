//! One in-memory primary-display frame per call. The session owns the visible,
//! consented share, its lifetime and its frame rate. No desktop is ever switched.
use anyhow::{bail, ensure, Result};
use jpeg_encoder::{ColorType, Encoder};
use std::{mem::size_of, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::{HANDLE, POINT},
    Graphics::Gdi::*,
    System::{RemoteDesktop::*, StationsAndDesktops::*, Threading::GetCurrentThreadId},
    UI::{
        HiDpi::{
            SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT,
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        },
        WindowsAndMessaging::{
            GetCursorPos, GetSystemMetrics, SM_CMONITORS, SM_CXSCREEN, SM_CYSCREEN,
        },
    },
};
use zeroize::Zeroizing;

use crate::video::Frame;

const MAX_JPEG: usize = 400 * 1024;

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
impl Drop for Dpi {
    fn drop(&mut self) {
        unsafe {
            SetThreadDpiAwarenessContext(self.0);
        }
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
                ReleaseDC(null_mut(), self.display);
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
    size: Size,
    pixels: Zeroizing<Vec<u8>>,
    jpeg: Zeroizing<Vec<u8>>,
    misses: u8,
    retry: u8,
}

impl EncodeCache {
    // Cursor location is separate from JPEG on the wire. Reuse only for
    // byte-identical pixels from this share, never across permissions.
    fn encode(&mut self, pixels: &[u8], size: Size) -> Result<Vec<u8>> {
        if self.retry != 0 {
            // Continuous motion: avoid retaining and comparing every frame.
            self.retry -= 1;
            return compress(pixels, size);
        }
        if self.size == size && !self.jpeg.is_empty() {
            if self.pixels.as_slice() == pixels {
                self.misses = 0;
                return Ok(self.jpeg.to_vec());
            }
            self.misses += 1;
            if self.misses >= 3 {
                *self = Self {
                    retry: 12,
                    ..Default::default()
                };
                return compress(pixels, size);
            }
        } else {
            self.misses = 0;
        }
        let jpeg = compress(pixels, size)?;
        if self.pixels.len() != pixels.len() {
            // Drop/wipe the previous frame before resizing its allocation.
            self.pixels = Zeroizing::new(pixels.to_vec());
        } else {
            self.pixels.copy_from_slice(pixels);
        }
        self.jpeg = Zeroizing::new(jpeg.clone());
        self.size = size;
        Ok(jpeg)
    }

    /// Capture exactly one frame. An error ends this share; do not request
    /// elevation or retry against any other desktop.
    pub fn capture(&mut self) -> Result<Frame> {
        capture_frame(self)
    }
}

fn capture_frame(cache: &mut EncodeCache) -> Result<Frame> {
    // Session integration tests must never sample the user's actual desktop.
    if cfg!(test) {
        return Ok(Frame {
            jpeg: cache.encode(&[0x68; 32 * 24 * 4], (32, 24))?,
            x: 123,
            y: 456,
        });
    }
    require_desktop()?;
    let old = unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    ensure!(!old.is_null(), "无法读取主屏物理尺寸");
    let _dpi = Dpi(old);
    let source = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    ensure!(source.0 > 0 && source.1 > 0, "主显示器不可用");
    let display = unsafe { GetDC(null_mut()) };
    ensure!(!display.is_null(), "无法获取屏幕设备");
    let mut surface = Surface {
        display,
        ..Surface::default()
    };
    surface.memory = unsafe { CreateCompatibleDC(display) };
    ensure!(!surface.memory.is_null(), "无法创建设备上下文");
    let (width, height) = fit(source, (1280, 800));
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
            StretchBlt(dc, 0, 0, width, height, display, 0, 0, source.0, source.1, SRCCOPY) != 0
                && GdiFlush() != 0,
            "无法读取主屏画面"
        );
    }
    let mut cursor = POINT::default();
    ensure!(
        unsafe { GetCursorPos(&mut cursor) } != 0,
        "无法读取指针位置"
    );
    // After GdiFlush the DIB is exclusively read until the surface drops.
    let pixels =
        unsafe { std::slice::from_raw_parts(pixels.cast::<u8>(), (width * height * 4) as usize) };
    let jpeg = cache.encode(pixels, (width, height))?;
    drop(surface);
    require_desktop()?;
    Ok(Frame {
        jpeg,
        x: coordinate(cursor.x, source.0),
        y: coordinate(cursor.y, source.1),
    })
}

#[cfg(test)]
pub fn capture() -> Result<Frame> {
    EncodeCache::default().capture()
}

fn compress(pixels: &[u8], size: Size) -> Result<Vec<u8>> {
    let first = encode(pixels, size, 74)?;
    if first.len() <= MAX_JPEG {
        return Ok(first);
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
    for quality in [58, 36, 20] {
        let jpeg = encode(&small, (w, h), quality)?;
        if jpeg.len() <= MAX_JPEG {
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
    fn synthetic_colour_blocks_only() {
        let mut pixels = Vec::new();
        for _ in 0..48 {
            for color in [[240, 0, 0, 0], [0, 240, 0, 0], [0, 0, 240, 0]] {
                for _ in 0..24 {
                    pixels.extend_from_slice(&color);
                }
            }
        }
        let jpeg = compress(&pixels, (72, 48)).unwrap();
        assert!(jpeg.starts_with(&[0xff, 0xd8]) && jpeg.ends_with(&[0xff, 0xd9]));
        assert!(jpeg.len() <= MAX_JPEG);
        assert!(compress(&pixels, (71, 48)).is_err());
    }
    #[test]
    fn cached_frames_match_encoder_even_after_pixel_or_dimension_change() {
        let mut encoder = EncodeCache::default();
        let mut pixels = vec![120; 72 * 48 * 4];
        let expected = compress(&pixels, (72, 48)).unwrap();
        assert_eq!(encoder.encode(&pixels, (72, 48)).unwrap(), expected);
        assert_eq!(encoder.encode(&pixels, (72, 48)).unwrap(), expected);
        pixels[..256].fill(0);
        let changed = encoder.encode(&pixels, (72, 48)).unwrap();
        assert_eq!(changed, compress(&pixels, (72, 48)).unwrap());
        assert_ne!(changed, expected);
        let rotated = encoder.encode(&pixels, (48, 72)).unwrap();
        assert_eq!(rotated, compress(&pixels, (48, 72)).unwrap());
        assert_ne!(rotated, changed);
        assert!(encoder.encode(&pixels[..4], (48, 72)).is_err());
    }
    #[test]
    fn continuous_motion_bypasses_cache_and_then_recovers() {
        let mut encoder = EncodeCache::default();
        for color in 0..4 {
            encoder.encode(&[color; 64], (4, 4)).unwrap();
        }
        assert_eq!(encoder.retry, 12);
        assert!(encoder.pixels.is_empty());
        for left in (0..12).rev() {
            encoder.encode(&[55; 64], (4, 4)).unwrap();
            assert_eq!(encoder.retry, left);
        }
        let expected = encoder.encode(&[55; 64], (4, 4)).unwrap();
        assert!(!encoder.pixels.is_empty());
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
                    black_box(compress(pixels, size).unwrap());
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
