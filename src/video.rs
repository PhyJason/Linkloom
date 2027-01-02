//! One explicitly approved display, in memory only. No audio or history.
//! Bounded queues apply backpressure; the WebView consumes only the newest frame.
#[path = "video_queue.rs"]
mod queue;
pub(crate) use queue::{mailbox, MediaRx, MediaTx, Part, Stream};
#[cfg(all(test, windows))]
use queue::FRAGMENT;
#[cfg(windows)]
use crate::screen;
use crate::wire::Msg;
use anyhow::{ensure, Result};
#[cfg(windows)]
use crossbeam_channel::{bounded, Receiver, TryRecvError};
use serde::{Deserialize, Serialize};
#[cfg(windows)]
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
#[cfg(windows)]
use std::time::Duration;
#[cfg(windows)]
use std::{sync::Mutex, thread, time::Instant};

#[derive(Serialize, Deserialize, Default, Debug, Copy, Clone, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    Saver,
    #[default]
    Balanced,
    Sharp,
}

#[derive(Serialize, Deserialize, Default, Debug, Copy, Clone, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PictureMode {
    #[default]
    Snapshot,
    Stream,
}

/// Bound the outgoing image without upscaling the source.
#[derive(Serialize, Deserialize, Default, Debug, Copy, Clone, PartialEq, Eq)]
pub enum Resolution {
    #[default]
    #[serde(rename = "auto")]
    Auto,
    #[serde(rename = "480")]
    R480,
    #[serde(rename = "720")]
    R720,
    #[serde(rename = "1080")]
    R1080,
}

#[cfg(windows)]
impl Resolution {
    pub(crate) fn bounds(self, quality: Quality, portrait: bool) -> (i32, i32) {
        let (w, h) = match self {
            Self::Auto => return quality.profile().max_size,
            Self::R480 => (854, 480),
            Self::R720 => (1280, 720),
            Self::R1080 => (1920, 1080),
        };
        if portrait { (h, w) } else { (w, h) }
    }
}

/// A capture ceiling, independent of dimensions and JPEG quality.
#[derive(Serialize, Deserialize, Default, Debug, Copy, Clone, PartialEq, Eq)]
#[serde(try_from = "String", into = "String")]
pub struct FrameRate(u8);

impl FrameRate {
    pub(crate) const MAX: u8 = 120;
    pub(crate) const AUTO: Self = Self(0);

    pub(crate) fn supported(self, custom: bool, extended: bool) -> bool {
        match self.0 {
            0 | 5 | 10 | 15 => true,
            24 | 30 | 45 | 60 => custom || extended,
            _ => custom,
        }
    }

    // Integral milliseconds are required by the Android native bridge.
    #[cfg(any(test, target_os = "android"))]
    fn interval_ms(self) -> Option<u16> {
        (self.0 != 0).then(|| 1000u16.div_ceil(u16::from(self.0)))
    }

    #[cfg(windows)]
    fn interval(self) -> Option<Duration> {
        (self.0 != 0).then(|| Duration::from_nanos(1_000_000_000u64.div_ceil(u64::from(self.0))))
    }
}

impl TryFrom<String> for FrameRate {
    type Error = &'static str;

    fn try_from(value: String) -> std::result::Result<Self, Self::Error> {
        if value == "auto" {
            return Ok(Self::AUTO);
        }
        if !value.is_empty() && value.len() <= 3 && !value.starts_with('0')
            && value.bytes().all(|b| b.is_ascii_digit())
        {
            if let Ok(n) = value.parse::<u8>() {
                if (1..=Self::MAX).contains(&n) {
                    return Ok(Self(n));
                }
            }
        }
        Err("invalid frame-rate ceiling")
    }
}

#[cfg(windows)]
impl FrameRate {
    pub(crate) fn as_fps(self) -> Option<u32> {
        (self.0 != 0).then_some(u32::from(self.0))
    }
}

impl From<FrameRate> for String {
    fn from(rate: FrameRate) -> Self {
        if rate == FrameRate::AUTO { "auto".into() } else { rate.0.to_string() }
    }
}

/// Application JPEG payload ceiling in decimal kilobits per second; 0 is auto.
#[derive(Serialize, Deserialize, Default, Debug, Copy, Clone, PartialEq, Eq)]
#[serde(try_from = "u32", into = "u32")]
pub struct Bitrate(u32);

impl TryFrom<u32> for Bitrate {
    type Error = &'static str;

    fn try_from(kbps: u32) -> std::result::Result<Self, Self::Error> {
        (kbps == 0 || (1000..=50000).contains(&kbps))
            .then_some(Self(kbps)).ok_or("invalid video bitrate ceiling")
    }
}

impl From<Bitrate> for u32 {
    fn from(rate: Bitrate) -> Self { rate.0 }
}

#[cfg(windows)]
impl Bitrate {
    pub(crate) fn as_bps(self) -> Option<u32> {
        (self.0 != 0).then_some(self.0.saturating_mul(1000))
    }

    /// Media pacing charges the size of a single JPEG, allowing just one
    /// frame of burst; no old images are held to satisfy the budget.
    fn cost(self, bytes: usize) -> Duration {
        if self.0 == 0 { return Duration::ZERO; }
        Duration::from_nanos((bytes as u64 * 8_000_000).div_ceil(u64::from(self.0)))
    }
}

#[cfg(windows)]
pub(crate) struct Profile {
    pub max_size: (i32, i32),
    pub jpeg: u8,
    interval: Duration,
}

#[cfg(windows)]
impl Quality {
    pub(crate) fn profile(self) -> Profile {
        // Keep every profile within the existing desktop and phone decoder limits.
        let (max_size, jpeg, ms) = match self {
            Self::Saver => ((960, 600), 54, 250),
            Self::Balanced => ((1280, 800), 74, 167),
            Self::Sharp => ((1280, 800), 89, 125),
        };
        Profile {
            max_size,
            jpeg,
            interval: Duration::from_millis(ms),
        }
    }

    fn interval(self, quick: bool) -> Duration {
        if quick && self != Self::Saver {
            Duration::from_millis(67)
        } else {
            self.profile().interval
        }
    }
}

#[cfg(any(test, target_os = "android"))]
pub(crate) fn phone_interval_ms(quick: bool, rate: FrameRate) -> i32 {
    rate.interval_ms().map_or(if quick { 83 } else { 200 }, i32::from)
}

#[cfg(windows)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FrameCodec {
    #[default]
    Jpeg,
    H264,
}

pub struct Frame {
    pub jpeg: Vec<u8>,
    pub x: u16,
    pub y: u16,
    #[cfg(windows)]
    pub codec: FrameCodec,
    #[cfg(windows)]
    pub encoded_bytes: usize,
}

impl Frame {
    pub fn jpeg(jpeg: Vec<u8>, x: u16, y: u16) -> Self {
        Self {
            jpeg,
            x,
            y,
            #[cfg(windows)]
            codec: FrameCodec::Jpeg,
            #[cfg(windows)]
            encoded_bytes: 0,
        }
    }

    #[cfg(windows)]
    pub fn h264_bmp(bmp: Vec<u8>, encoded_bytes: usize, x: u16, y: u16) -> Self {
        Self {
            jpeg: bmp,
            x,
            y,
            codec: FrameCodec::H264,
            encoded_bytes,
        }
    }
}

#[cfg(windows)]
#[derive(Debug, PartialEq, Eq)]
enum Update {
    Image,
    Cursor,
    None,
}

#[cfg(windows)]
#[derive(Default)]
struct Adaptive {
    jpeg: Option<(blake3::Hash, Instant)>,
    pulse: Option<((u16, u16), Instant)>,
}

#[cfg(windows)]
impl Adaptive {
    fn update(&mut self, frame: &Frame, now: Instant) -> Update {
        let digest = blake3::hash(&frame.jpeg);
        let cursor = (frame.x, frame.y);
        // A bounded refresh recovers from a skipped/failed WebView decode or
        // a minimized viewer even when the screen has not changed at all.
        if self.jpeg.is_none_or(|(last, at)| {
            last != digest || now.duration_since(at) >= Duration::from_secs(2)
        }) {
            self.jpeg = Some((digest, now));
            self.pulse = Some((cursor, now));
            Update::Image
        } else if self.pulse.is_none_or(|(last, at)| {
            cursor != last || now.duration_since(at) >= Duration::from_millis(750)
        }) {
            self.pulse = Some((cursor, now));
            Update::Cursor
        } else {
            Update::None
        }
    }
}

#[cfg(windows)]
pub(crate) struct FrameWake {
    pending: AtomicBool,
    notify: Box<dyn Fn() + Send + Sync>,
}

#[cfg(windows)]
impl FrameWake {
    pub(crate) fn new(notify: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            notify: Box::new(notify),
            pending: AtomicBool::new(false),
        }
    }

    pub(crate) fn post(&self) {
        if !self.pending.swap(true, Ordering::AcqRel) {
            (self.notify)();
        }
    }

    pub(crate) fn ready(&self) {
        self.pending.store(false, Ordering::Release);
    }
}

pub(crate) const MAX_FRAME: usize = 400 * 1024;
#[cfg(windows)]
#[derive(Default, Clone, Copy)]
struct CaptureSettings {
    mode: PictureMode,
    quality: Quality,
    frame_rate: FrameRate,
    bitrate: Bitrate,
    resolution: Resolution,
}

#[cfg(windows)]
impl CaptureSettings {
    fn interval(self, quick: bool) -> Duration {
        self.frame_rate.interval().unwrap_or_else(
            || match self.mode {
                PictureMode::Stream => Duration::from_millis(if quick { 34 } else { 42 }),
                PictureMode::Snapshot => self.quality.interval(quick),
            },
        )
    }
}

#[cfg(windows)]
pub struct Sender {
    stream: Arc<Stream>,
    error: Receiver<String>,
    settings: Arc<Mutex<CaptureSettings>>,
    paused: Arc<AtomicBool>,
}
#[cfg(windows)]
impl Sender {
    // Called only after an explicit "view" permission, never for edge/keyboard sharing.
    pub fn start(id: u32, tx: MediaTx, target: screen::Target, smart: bool, quick: bool) -> Self {
        let stream = Arc::new(Stream::default());
        let signal = stream.clone();
        let (fail, error) = bounded(1);
        let settings = Arc::new(Mutex::new(CaptureSettings::default()));
        let selected = settings.clone();
        let paused = Arc::new(AtomicBool::new(false));
        let is_paused = paused.clone();
        thread::spawn(move || {
            let mut capture = screen::EncodeCache::default();
            let mut adaptive = Adaptive::default();
            let mut last_image: Option<(Instant, usize)> = None;
            let mut was_paused = false;
            while !signal.stopped() {
                if is_paused.load(Ordering::Acquire) {
                    was_paused = true;
                    thread::sleep(Duration::from_millis(20));
                    continue;
                }
                if was_paused {
                    was_paused = false;
                    adaptive = Adaptive::default();
                    last_image = None;
                }
                let tick = Instant::now();
                // Take exactly one snapshot per frame. Never hold the lock
                // through capture, JPEG encoding, backpressure or sleep.
                let config = *selected.lock().unwrap();
                if let Some((sent, bytes)) = last_image {
                    let remaining = config.bitrate.cost(bytes).saturating_sub(tick.duration_since(sent));
                    if !remaining.is_zero() {
                        // Follow the bitrate deadline instead of rounding it to a whole
                        // frame period. Recheck settings and cancellation during a long wait.
                        thread::sleep(remaining.min(Duration::from_millis(10)));
                        continue;
                    }
                }
                let result = capture.capture_at(&target, config.quality, config.resolution).and_then(|frame| {
                    if signal.stopped() {
                        return Ok(());
                    }
                    let update = if smart && config.mode == PictureMode::Snapshot {
                        adaptive.update(&frame, tick)
                    } else {
                        Update::Image
                    };
                    match update {
                        Update::Image => {
                            last_image = Some((Instant::now(), frame.jpeg.len()));
                            tx.frame(&signal, id, frame)
                        }
                        Update::Cursor => tx.pulse(&signal, id, frame.x, frame.y),
                        Update::None => Ok(()),
                    }
                });
                if let Err(e) = result {
                    let _ = fail.try_send(e.to_string());
                    break;
                }
                thread::sleep(config.interval(quick).saturating_sub(tick.elapsed()));
            }
        });
        Self {
            stream,
            error,
            settings,
            paused,
        }
    }
    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::Release);
    }
    pub(crate) fn snapshot(&self) -> (Quality, FrameRate, Bitrate, Resolution) {
        let c = *self.settings.lock().unwrap();
        (c.quality, c.frame_rate, c.bitrate, c.resolution)
    }
    pub fn set_mode(&self, mode: PictureMode) {
        self.settings.lock().unwrap().mode = mode;
    }
    pub fn set_quality(&self, quality: Quality) {
        self.settings.lock().unwrap().quality = quality;
    }
    pub fn set_frame_rate(&self, rate: FrameRate) {
        self.settings.lock().unwrap().frame_rate = rate;
    }
    pub fn set_bitrate(&self, rate: Bitrate) {
        self.settings.lock().unwrap().bitrate = rate;
    }
    pub fn set_resolution(&self, resolution: Resolution) {
        self.settings.lock().unwrap().resolution = resolution;
    }
    pub fn failure(&self) -> Option<String> {
        match self.error.try_recv() {
            Ok(e) => Some(e),
            Err(TryRecvError::Disconnected) => Some("画面共享已停止".into()),
            Err(TryRecvError::Empty) => None,
        }
    }
}
#[cfg(windows)]
impl Drop for Sender {
    fn drop(&mut self) {
        self.stream.stop();
    }
}
#[derive(Default)]
pub struct Decoder {
    bytes: Vec<u8>,
}
impl Decoder {
    pub fn push(&mut self, msg: Msg) -> Result<Option<Frame>> {
        let Msg::Picture {
            first,
            last,
            x,
            y,
            data,
            ..
        } = msg
        else {
            anyhow::bail!("非画面帧")
        };
        if first {
            ensure!(data.len() <= MAX_FRAME, "画面帧异常");
            self.bytes = data;
        } else {
            ensure!(
                !self.bytes.is_empty() && data.len() <= MAX_FRAME - self.bytes.len(),
                "画面帧异常"
            );
            let needed = self.bytes.len() + data.len();
            let capacity = self.bytes.capacity();
            if needed > capacity {
                // Keep amortized growth without jumping from 384 to 768 KiB
                // when assembling the last short fragment of a 400 KiB image.
                let wanted = (capacity * 2).max(needed).min(MAX_FRAME);
                self.bytes.reserve_exact(wanted - self.bytes.len());
            }
            self.bytes.extend_from_slice(&data);
        }
        if !last {
            return Ok(None);
        }
        let jpeg = std::mem::take(&mut self.bytes);
        ensure!(
            jpeg.starts_with(&[255, 216, 255]) && jpeg.ends_with(&[255, 217]),
            "图像格式错误"
        );
        Ok(Some(Frame::jpeg(jpeg, x, y)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(windows)]
    use crate::wire::Wire;
    #[cfg(windows)]
    use std::net::{TcpListener, TcpStream};

    #[cfg(windows)]
    fn pair(encrypted: bool) -> Result<(Wire, Wire)> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let addr = listener.local_addr()?;
        let peer =
            thread::spawn(move || Wire::connect(listener.accept().unwrap().0, false, encrypted));
        let a = Wire::connect(TcpStream::connect(addr)?, true, encrypted)?;
        Ok((a, peer.join().unwrap()?))
    }

    #[cfg(windows)]
    #[test]
    fn quality_names_and_defaults_are_stable() {
        assert_eq!(Quality::default(), Quality::Balanced);
        for (quality, name, ms) in [
            (Quality::Saver, "saver", 250),
            (Quality::Balanced, "balanced", 167),
            (Quality::Sharp, "sharp", 125),
        ] {
            assert_eq!(serde_json::to_value(quality).unwrap(), name);
            assert_eq!(quality.profile().interval, Duration::from_millis(ms));
        }
        assert_eq!(Quality::Saver.interval(true), Duration::from_millis(250));
        assert_eq!(Quality::Balanced.interval(true), Duration::from_millis(67));
        assert_eq!(Quality::Sharp.interval(true), Duration::from_millis(67));
    }

    #[test]
    fn phone_cadence_requires_negotiation_and_a_nonrelay_path() {
        assert_eq!(phone_interval_ms(false, FrameRate::AUTO), 200);
        assert_eq!(phone_interval_ms(true, FrameRate::AUTO), 83);
        let mut link = crate::model::Link::default();
        assert!(!link.quick_video());
        link.extra.caps.quick_video = true;
        link.route = "中继".into();
        assert!(!link.quick_video());
        for path in ["局域网", "UDP 直连"] {
            link.route = path.into();
            assert!(link.quick_video());
        }
    }

    #[test]
    fn manual_frame_rates_are_bounded_and_ignore_the_automatic_cadence() {
        for (rate, label, interval) in [
            (FrameRate(5), "5", 200),
            (FrameRate(10), "10", 100),
            (FrameRate(15), "15", 67),
            (FrameRate(24), "24", 42),
            (FrameRate(30), "30", 34),
            (FrameRate(45), "45", 23),
            (FrameRate(60), "60", 17),
        ] {
            assert_eq!(serde_json::to_value(rate).unwrap(), label);
            for quick in [false, true] {
                assert_eq!(phone_interval_ms(quick, rate), interval);
                #[cfg(windows)]
                for quality in [Quality::Saver, Quality::Balanced, Quality::Sharp] {
                    let settings = CaptureSettings { quality, frame_rate: rate, ..Default::default() };
                    assert_eq!(settings.interval(quick), rate.interval().unwrap());
                }
            }
        }
        let custom = FrameRate::try_from("119".to_owned()).unwrap();
        assert_eq!(phone_interval_ms(true, custom), 9);
        assert!(!custom.supported(false, false) && !custom.supported(false, true));
        assert!(custom.supported(true, false));
        assert!(FrameRate(10).supported(false, false));
        assert!(!FrameRate(60).supported(false, false) && FrameRate(60).supported(false, true));
        let maximum = serde_json::from_str::<FrameRate>(r#""120""#).unwrap();
        assert_eq!(maximum, FrameRate(120));
        #[cfg(windows)]
        assert_eq!(maximum.interval().unwrap().as_nanos(), 8_333_334);
        for invalid in ["0", "121", "15.0", "+15", "015", " 15", "", "999", "１５"] {
            assert!(FrameRate::try_from(invalid.to_owned()).is_err(), "{invalid}");
        }
        assert!(serde_json::from_str::<FrameRate>("15").is_err());
    }

    #[cfg(windows)]
    #[test]
    fn jpeg_budget_is_based_on_payload_not_capture_cadence() {
        let minimum = Bitrate::try_from(1000).unwrap();
        assert_eq!(minimum.cost(125_000), Duration::from_secs(1));
        assert_eq!(minimum.cost(MAX_FRAME), Duration::from_nanos(3_276_800_000));
        assert_eq!(Bitrate::try_from(16_000).unwrap().cost(50_000), Duration::from_millis(25));
        assert_eq!(Bitrate::default().cost(MAX_FRAME), Duration::ZERO);
        for invalid in [1, 999, 50_001, u32::MAX] {
            assert!(Bitrate::try_from(invalid).is_err());
            assert!(serde_json::from_str::<Bitrate>(&invalid.to_string()).is_err());
        }
    }

    #[cfg(windows)]
    #[test]
    fn adaptive_never_skips_changed_jpeg_and_recovers_with_a_full_refresh() -> Result<()> {
        let target = screen::Target::resolve("")?;
        let mut capture = screen::EncodeCache::default();
        let mut frame = capture.capture(&target, Quality::Balanced)?;
        let at = Instant::now();
        let mut adaptive = Adaptive::default();
        let mut decide = |frame: &Frame, ms| adaptive.update(frame, at + Duration::from_millis(ms));
        assert_eq!(decide(&frame, 0), Update::Image);
        assert_eq!(decide(&frame, 124), Update::None);
        frame.x += 1;
        assert_eq!(decide(&frame, 125), Update::Cursor);
        assert_eq!(decide(&frame, 874), Update::None);
        assert_eq!(decide(&frame, 875), Update::Cursor);
        assert_eq!(decide(&frame, 1999), Update::Cursor);
        assert_eq!(decide(&frame, 2000), Update::Image);
        let sharp = capture.capture(&target, Quality::Sharp)?;
        assert_ne!(frame.jpeg, sharp.jpeg);
        assert_eq!(decide(&sharp, 2125), Update::Image);
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn coalesced_frame_wake_rearms_after_each_ui_turn() {
        use std::sync::atomic::AtomicUsize;
        let signals = Arc::new(AtomicUsize::new(0));
        let observed = signals.clone();
        let wake = FrameWake::new(move || { observed.fetch_add(1, Ordering::Relaxed); });
        for _ in 0..100 { wake.post(); }
        assert_eq!(signals.load(Ordering::Relaxed), 1);
        wake.ready();
        wake.post();
        assert_eq!(signals.load(Ordering::Relaxed), 2);
    }

    #[cfg(windows)]
    #[test]
    fn static_720p_payload_over_ten_seconds() -> Result<()> {
        let (w, h) = (1280, 720);
        let mut pixels = vec![0; w * h * 3];
        for (i, pixel) in pixels.as_chunks_mut::<3>().0.iter_mut().enumerate() {
            let (x, y) = (i % w, i / w);
            pixel.copy_from_slice(&[
                (x / 4 + y / 8) as u8,
                (x / 5 + y / 3) as u8,
                if (x / 43 + y / 29).is_multiple_of(2) { 168 } else { 58 },
            ]);
        }
        let mut frame = Frame::jpeg(Vec::new(), 120, 2500);
        jpeg_encoder::Encoder::new(&mut frame.jpeg, Quality::Sharp.profile().jpeg)
            .encode(&pixels, w as u16, h as u16, jpeg_encoder::ColorType::Rgb)?;
        assert!(frame.jpeg.len() <= MAX_FRAME);
        let image_bytes = frame.jpeg.len() + 10 * frame.jpeg.len().div_ceil(FRAGMENT);
        let at = Instant::now();
        for (moving, expected_pulses) in [(false, 10), (true, 75)] {
            let mut adaptive = Adaptive::default();
            let mut images = 0;
            let mut pulses = 0;
            for sample in 0..80 {
                if moving { frame.x += 1; }
                match adaptive.update(&frame, at + Duration::from_millis(sample * 125)) {
                    Update::Image => images += 1,
                    Update::Cursor => pulses += 1,
                    Update::None => {}
                }
            }
            assert_eq!((images, pulses), (5, expected_pulses));
            let after = images * image_bytes + pulses * 9;
            println!("moving_cursor={moving}: {} -> {after} picture/pulse bytes (80 -> {images} JPEGs, {pulses} pulses)", 80 * image_bytes);
        }
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn live_quality_change_reencodes_static_synthetic_frame() -> Result<()> {
        let target = screen::Target::resolve("")?;
        let (a, b) = pair(true)?;
        let sender = Sender::start(1, a.video.clone(), target.clone(), true, false);
        let mut decoder = Decoder::default();
        let mut previous = Vec::new();
        for quality in [
            Quality::Balanced,
            Quality::Sharp,
            Quality::Saver,
            Quality::Balanced,
        ] {
            let expected = screen::EncodeCache::default()
                .capture(&target, quality)?
                .jpeg;
            assert_ne!(previous, expected);
            if !previous.is_empty() {
                sender.set_quality(quality);
            }
            let deadline = Instant::now() + Duration::from_secs(3);
            loop {
                let msg = b.rx.recv_deadline(deadline)?;
                if matches!(msg, Msg::FramePulse { .. }) {
                    continue;
                }
                if let Some(frame) = decoder.push(msg)? {
                    if frame.jpeg == expected {
                        break;
                    }
                    // One or more frames may have already been in flight.
                    assert_eq!(frame.jpeg, previous);
                }
            }
            previous = expected;
        }
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "synthetic loopback timing; run explicitly"]
    fn local_jpeg_frame_rate_probe() -> Result<()> {
        for (rate, requested) in [(FrameRate(15), 15), (FrameRate(73), 73), (FrameRate(120), 120)] {
            let (a, b) = pair(true)?;
            let sender = Sender::start(1, a.video.clone(), screen::Target::resolve("")?, false, true);
            let next_frame = || -> Result<()> {
                loop {
                    if matches!(b.rx.recv_timeout(Duration::from_secs(3))?, Msg::Picture { last: true, .. }) {
                        return Ok(());
                    }
                }
            };
            sender.set_frame_rate(rate);
            // Exclude the frame that may already be on the wire when switching.
            next_frame()?;
            next_frame()?;
            let start = Instant::now();
            let samples = requested * 2;
            for _ in 0..samples {
                next_frame()?;
            }
            println!("requested={requested} fps, synthetic loopback={:.2} fps", f64::from(samples) / start.elapsed().as_secs_f64());
        }
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn synthetic_video_over_clear_file_profile() -> Result<()> {
        let (a, b) = pair(false)?;
        let mut jpeg = vec![];
        let pixels = (0..800 * 480 * 3usize)
            .map(|n| ((n * n.wrapping_add(521)) % 251) as u8)
            .collect::<Vec<_>>();
        jpeg_encoder::Encoder::new(&mut jpeg, 65).encode(
            &pixels,
            800,
            480,
            jpeg_encoder::ColorType::Rgb,
        )?;
        assert!(jpeg.len() > FRAGMENT);
        let expected = jpeg.clone();
        let sample = Frame::jpeg(jpeg, 1000, 2000);
        a.video.frame(&Arc::default(), 42, sample)?;
        let mut decoder = Decoder::default();
        loop {
            let msg = b.rx.recv_timeout(Duration::from_secs(4))?;
            if let Some(f) = decoder.push(msg)? {
                assert_eq!(f.jpeg, expected);
                assert_eq!((f.x, f.y), (1000, 2000));
                return Ok(());
            }
        }
    }
    #[test]
    fn rejects_orphan_and_oversized_messages() {
        let part = |first: bool, n: usize| Msg::Picture {
            id: 1,
            first,
            last: false,
            x: 0,
            y: 0,
            data: vec![0; n],
        };
        let mut dec = Decoder::default();
        assert!(dec.push(part(false, 10)).is_err());
        assert!(dec.push(part(true, MAX_FRAME + 1)).is_err());
    }

    #[test]
    fn reassembly_does_not_double_past_the_frame_budget() -> Result<()> {
        let mut jpeg = vec![99; MAX_FRAME];
        jpeg[..3].copy_from_slice(&[255, 216, 255]);
        jpeg[MAX_FRAME - 2..].copy_from_slice(&[255, 217]);
        let chunks = jpeg.chunks(queue::FRAGMENT);
        let count = chunks.len();
        let mut decoder = Decoder::default();
        for (i, data) in chunks.enumerate() {
            let frame = decoder.push(Msg::Picture {
                id: 1,
                first: i == 0,
                last: i == count - 1,
                x: 11,
                y: 22,
                data: data.to_vec(),
            })?;
            if i == count - 1 {
                let frame = frame.unwrap();
                assert_eq!(frame.jpeg, jpeg);
                assert_eq!((frame.x, frame.y), (11, 22));
                assert!(frame.jpeg.capacity() <= MAX_FRAME);
            } else {
                assert!(frame.is_none());
                assert!(decoder.bytes.capacity() <= MAX_FRAME);
            }
        }
        Ok(())
    }
}
