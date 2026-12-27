//! One explicitly approved display, in memory only. No audio or history.
//! Bounded queues apply backpressure; the WebView consumes only the newest frame.
#[cfg(windows)]
use crate::screen;
use crate::wire::Msg;
use anyhow::{ensure, Result};
use crossbeam_channel::Sender as Queue;
#[cfg(windows)]
use crossbeam_channel::{bounded, Receiver, TryRecvError};
use serde::{Deserialize, Serialize};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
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
}

pub struct Frame {
    pub jpeg: Vec<u8>,
    pub x: u16,
    pub y: u16,
}

pub(crate) const MAX_FRAME: usize = 400 * 1024;
const CHUNK: usize = 60_000;
pub(crate) fn publish(
    tx: &Queue<Msg>,
    stop: &Arc<AtomicBool>,
    id: u32,
    frame: &Frame,
) -> Result<()> {
    ensure!(
        !frame.jpeg.is_empty() && frame.jpeg.len() <= MAX_FRAME,
        "画面尺寸过大"
    );
    let chunks = frame.jpeg.chunks(CHUNK);
    let count = chunks.len();
    for (i, chunk) in chunks.enumerate() {
        if stop.load(Ordering::Acquire) {
            break;
        }
        let part = Msg::Picture {
            stop: Some(stop.clone()),
            id,
            first: i == 0,
            last: i + 1 == count,
            x: frame.x,
            y: frame.y,
            data: chunk.to_vec(),
        };
        tx.send_timeout(part, Duration::from_millis(1800))
            .map_err(|_| anyhow::anyhow!("画面传输拥堵，请稍后重连"))?;
    }
    Ok(())
}
#[cfg(windows)]
pub struct Sender {
    stop: Arc<AtomicBool>,
    error: Receiver<String>,
    quality: Arc<Mutex<Quality>>,
}
#[cfg(windows)]
impl Sender {
    // Called only after an explicit "view" permission, never for edge/keyboard sharing.
    pub fn start(id: u32, tx: Queue<Msg>, target: screen::Target) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let signal = stop.clone();
        let (fail, error) = bounded(1);
        let quality = Arc::new(Mutex::new(Quality::default()));
        let selected = quality.clone();
        thread::spawn(move || {
            let mut capture = screen::EncodeCache::default();
            while !signal.load(Ordering::Acquire) {
                let tick = Instant::now();
                // Take exactly one snapshot per frame. Never hold the lock
                // through capture, JPEG encoding, backpressure or sleep.
                let quality = *selected.lock().unwrap();
                if let Err(e) = capture
                    .capture(&target, quality)
                    .and_then(|frame| publish(&tx, &signal, id, &frame))
                {
                    let _ = fail.try_send(e.to_string());
                    break;
                }
                thread::sleep(quality.profile().interval.saturating_sub(tick.elapsed()));
            }
        });
        Self {
            stop,
            error,
            quality,
        }
    }
    pub fn set_quality(&self, quality: Quality) {
        *self.quality.lock().unwrap() = quality;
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
        self.stop.store(true, Ordering::Release);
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
            self.bytes.clear();
            ensure!(data.len() <= MAX_FRAME, "画面帧异常");
            self.bytes = data;
        } else {
            ensure!(
                !self.bytes.is_empty() && data.len() <= MAX_FRAME - self.bytes.len(),
                "画面帧异常"
            );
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
        Ok(Some(Frame { jpeg, x, y }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::Wire;
    use std::net::{TcpListener, TcpStream};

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
    }

    #[test]
    fn live_quality_change_reencodes_static_synthetic_frame() -> Result<()> {
        let target = screen::Target::resolve("")?;
        let (tx, rx) = bounded(2);
        let sender = Sender::start(1, tx, target.clone());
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
                if let Some(frame) = decoder.push(rx.recv_deadline(deadline)?)? {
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

    #[test]
    fn synthetic_video_over_clear_file_profile() -> Result<()> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let addr = listener.local_addr()?;
        let second =
            thread::spawn(move || Wire::connect(listener.accept().unwrap().0, false, false));
        let a = Wire::connect(TcpStream::connect(addr)?, true, false)?;
        let b = second.join().unwrap()?;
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
        assert!(jpeg.len() > CHUNK);
        let sample = Frame {
            jpeg,
            x: 1000,
            y: 2000,
        };
        publish(&a.tx, &Arc::default(), 42, &sample)?;
        let mut decoder = Decoder::default();
        loop {
            let msg = b.rx.recv_timeout(Duration::from_secs(4))?;
            if let Some(f) = decoder.push(msg)? {
                assert_eq!(f.jpeg, sample.jpeg);
                assert_eq!((f.x, f.y), (1000, 2000));
                return Ok(());
            }
        }
    }
    #[test]
    fn rejects_orphan_and_oversized_messages() {
        let part = |first: bool, n: usize| Msg::Picture {
            stop: None,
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
}
