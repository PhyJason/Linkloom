//! Thread-bound Media Foundation encoder. The capture/consent and transport
//! owners are separate; this module only accepts buffers from its caller.
#![allow(dead_code)] // Reserved for the native video-track integration.
use std::{
    ffi::{c_char, CStr},
    marker::PhantomData,
    ptr::{null, null_mut, NonNull},
    rc::Rc,
};

pub(crate) const MAX_ACCESS_UNIT: usize = 2 * 1024 * 1024;
const OK: i32 = 0;
const PENDING: i32 = 1;
const SMALL: i32 = 2;
const INVALID: i32 = 3;
const FAILED: i32 = 4;

#[derive(Clone, Copy)]
#[repr(C)]
struct NativeConfig {
    width: u32,
    height: u32,
    fps: u32,
    bitrate: u32,
    hardware: u32,
}

#[derive(Clone, Copy, Default)]
#[repr(C)]
struct Metadata {
    length: usize,
    pts: i64,
    duration: i64,
    keyframe: u32,
    profile: u32,
}

#[repr(C)]
struct NativeEncoder {
    _opaque: [u8; 0],
}

unsafe extern "C" {
    fn ll_h264_open(config: *const NativeConfig, out: *mut *mut NativeEncoder) -> i32;
    fn ll_h264_close(encoder: *mut NativeEncoder) -> i32;
    fn ll_h264_submit(
        encoder: *mut NativeEncoder,
        format: u32,
        first: *const u8,
        first_len: usize,
        first_pitch: usize,
        second: *const u8,
        second_len: usize,
        second_pitch: usize,
    ) -> i32;
    fn ll_h264_receive(
        encoder: *mut NativeEncoder,
        dst: *mut u8,
        capacity: usize,
        metadata: *mut Metadata,
    ) -> i32;
    fn ll_h264_keyframe(encoder: *mut NativeEncoder) -> i32;
    fn ll_h264_error(dst: *mut c_char, capacity: usize) -> usize;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Error {
    InvalidInput,
    Backend(String),
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidInput => f.write_str("invalid H.264 dimensions, rate or pixel planes"),
            Self::Backend(msg) => write!(f, "Windows H.264: {msg}"),
        }
    }
}
impl std::error::Error for Error {}

fn error(code: i32) -> Error {
    match code {
        INVALID => Error::InvalidInput,
        FAILED => {
            let mut message = [0 as c_char; 256];
            // Native ll_h264_error always null-terminates this sized buffer.
            let text = unsafe {
                ll_h264_error(message.as_mut_ptr(), message.len());
                CStr::from_ptr(message.as_ptr())
                    .to_string_lossy()
                    .into_owned()
            };
            Error::Backend(text)
        }
        other => Error::Backend(format!("unexpected native status {other}")),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Backend {
    /// Built-in software encoder. No driver dependency.
    Software,
    /// Require a hardware MFT; never silently downgrade.
    Hardware,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Config {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub bitrate: u32,
    pub backend: Backend,
}

#[derive(Clone, Copy)]
pub(crate) struct Plane<'a> {
    pub data: &'a [u8],
    pub pitch: usize,
}

pub(crate) enum Pixels<'a> {
    Bgra(Plane<'a>),
    /// Y plus an interleaved UV plane in studio-range NV12.
    Nv12 {
        y: Plane<'a>,
        uv: Plane<'a>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Submitted {
    Accepted,
    /// Frame was not consumed. Pump output before submitting again.
    Pending,
}

#[derive(Debug)]
pub(crate) struct AccessUnit {
    pub annex_b: Vec<u8>,
    pub pts_100ns: i64,
    pub duration_100ns: i64,
    pub keyframe: bool,
    pub profile_level_id: Option<u32>,
}

pub(crate) struct Encoder {
    handle: NonNull<NativeEncoder>,
    /// Explicitly forbid Send/Sync. Construct inside its dedicated owner
    /// thread, never on an STA UI thread.
    _thread: PhantomData<Rc<()>>,
}

impl Encoder {
    pub fn open(c: Config) -> Result<Self, Error> {
        let c = NativeConfig {
            width: c.width,
            height: c.height,
            fps: c.fps,
            bitrate: c.bitrate,
            hardware: u32::from(c.backend == Backend::Hardware),
        };
        let mut handle = null_mut();
        // The native library copies settings and creates a thread-owned MFT.
        let status = unsafe { ll_h264_open(&c, &mut handle) };
        if status != OK {
            return Err(error(status));
        }
        Ok(Self {
            handle: NonNull::new(handle)
                .ok_or_else(|| Error::Backend("unexpected null encoder".into()))?,
            _thread: PhantomData,
        })
    }

    pub fn submit(&mut self, source: Pixels<'_>) -> Result<Submitted, Error> {
        let (format, first, second) = match source {
            Pixels::Bgra(bgra) => (1, bgra, None),
            Pixels::Nv12 { y, uv } => (2, y, Some(uv)),
        };
        let (ptr, len, pitch) = second
            .map(|p| (p.data.as_ptr(), p.data.len(), p.pitch))
            .unwrap_or((null(), 0, 0));
        // Borrows remain alive, and the library checks all lengths/pitches
        // before reading and copies pixels before returning to Rust.
        let status = unsafe {
            ll_h264_submit(
                self.handle.as_ptr(),
                format,
                first.data.as_ptr(),
                first.data.len(),
                first.pitch,
                ptr,
                len,
                pitch,
            )
        };
        match status {
            OK => Ok(Submitted::Accepted),
            PENDING => Ok(Submitted::Pending),
            other => Err(error(other)),
        }
    }

    pub fn receive(&mut self) -> Result<Option<AccessUnit>, Error> {
        let mut info = Metadata::default();
        // A zero-capacity query peeks without consuming.
        let status = unsafe { ll_h264_receive(self.handle.as_ptr(), null_mut(), 0, &mut info) };
        match status {
            PENDING => return Ok(None),
            SMALL => {}
            other => return Err(error(other)),
        }
        if !(1..=MAX_ACCESS_UNIT).contains(&info.length) {
            return Err(Error::Backend("oversized or empty access unit".into()));
        }
        let mut annex_b = vec![0; info.length];
        // No other thread can change the encoder between the peek and pop.
        let status = unsafe {
            ll_h264_receive(
                self.handle.as_ptr(),
                annex_b.as_mut_ptr(),
                annex_b.len(),
                &mut info,
            )
        };
        if status != OK {
            return Err(error(status));
        }
        if info.length != annex_b.len() || info.pts < 0 || info.duration <= 0 {
            return Err(Error::Backend("unexpected access unit metadata".into()));
        }
        Ok(Some(AccessUnit {
            annex_b,
            pts_100ns: info.pts,
            duration_100ns: info.duration,
            keyframe: info.keyframe != 0,
            profile_level_id: (info.profile != 0).then_some(info.profile),
        }))
    }

    pub fn request_keyframe(&mut self) -> Result<(), Error> {
        let status = unsafe { ll_h264_keyframe(self.handle.as_ptr()) };
        if status == OK {
            Ok(())
        } else {
            Err(error(status))
        }
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        // Every method and Drop run on the owning thread in safe Rust.
        let status = unsafe { ll_h264_close(self.handle.as_ptr()) };
        debug_assert_eq!(status, OK);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn accepts_codec(backend: Backend) -> Result<(), Error> {
        let config = Config {
            width: 320,
            height: 192,
            fps: 60,
            bitrate: 1_500_000,
            backend,
        };
        assert!(matches!(
            Encoder::open(Config {
                width: 321,
                ..config
            }),
            Err(Error::InvalidInput)
        ));
        let mut encoder = Encoder::open(config)?;
        assert!(encoder.receive()?.is_none());
        assert_eq!(
            encoder.submit(Pixels::Bgra(Plane {
                data: &[0; 100],
                pitch: 320 * 4
            })),
            Err(Error::InvalidInput)
        );
        let bgra = vec![187; 320 * 4 * 192];
        let y = vec![82; 320 * 192];
        let uv = vec![128; 320 * 96];
        let until = Instant::now() + Duration::from_secs(4);
        let mut accepted = 0_i64;
        let mut output = 0_i64;
        let mut requested = false;
        let mut regained = false;
        while output < 10 && Instant::now() < until {
            if let Some(unit) = encoder.receive()? {
                assert!(
                    unit.annex_b.starts_with(&[0, 0, 0, 1]) || unit.annex_b.starts_with(&[0, 0, 1])
                );
                assert_eq!(unit.pts_100ns, output * 10_000_000 / 60);
                assert!(unit.duration_100ns > 0 && unit.annex_b.len() <= MAX_ACCESS_UNIT);
                if output == 0 || output == 4 {
                    let typed = |nal| {
                        unit.annex_b
                            .windows(4)
                            .any(|b| b[..3] == [0, 0, 1] && b[3] & 31 == nal)
                    };
                    assert!(unit.keyframe && typed(7) && typed(8) && typed(5));
                    assert!(unit.profile_level_id.is_some());
                    regained |= output == 4;
                }
                output += 1;
            }
            if accepted == 4 && !requested {
                encoder.request_keyframe()?;
                encoder.request_keyframe()?; // Coalesces until accepted input.
                requested = true;
            }
            if accepted < 13 {
                let source = if accepted % 2 == 0 {
                    Pixels::Bgra(Plane {
                        data: &bgra,
                        pitch: 320 * 4,
                    })
                } else {
                    Pixels::Nv12 {
                        y: Plane {
                            data: &y,
                            pitch: 320,
                        },
                        uv: Plane {
                            data: &uv,
                            pitch: 320,
                        },
                    }
                };
                if encoder.submit(source)? == Submitted::Accepted {
                    accepted += 1;
                    continue;
                }
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(output, 10);
        assert!(regained);
        Ok(())
    }

    #[test]
    fn software_bgra_nv12_and_requested_idr() -> Result<(), Error> {
        accepts_codec(Backend::Software)
    }

    #[test]
    #[ignore = "requires a hardware H.264 MFT; no desktop, audio, or network"]
    fn hardware_bgra_nv12_and_requested_idr() -> Result<(), Error> {
        accepts_codec(Backend::Hardware)
    }
}
