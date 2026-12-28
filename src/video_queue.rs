//! A single replaceable, unsent image. Once a JPEG starts, only cancellation
//! can interrupt it: the peer still receives the existing binary fragments.
use super::{Frame, MAX_FRAME};
use anyhow::{ensure, Result};
use crossbeam_channel::{bounded, Receiver, Sender, TrySendError};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::Instant,
};

// Smaller than the wire limit so keyboard/stop can run between media writes
// without waiting on a full 60 KB of video. File chunk sizes are unchanged.
pub(crate) const FRAGMENT: usize = 24 * 1024;

#[derive(Default)]
pub(crate) struct Stream {
    stopped: AtomicBool,
    written: Mutex<Option<Instant>>,
}

impl Stream {
    pub(crate) fn stop(&self) {
        self.stopped.store(true, Ordering::Release);
    }

    pub(super) fn stopped(&self) -> bool {
        self.stopped.load(Ordering::Acquire)
    }

    #[cfg(any(test, target_os = "android"))]
    pub(crate) fn last_written(&self) -> Option<Instant> {
        *self.written.lock().unwrap()
    }
}

struct Packet {
    stream: Arc<Stream>,
    id: u32,
    x: u16,
    y: u16,
    jpeg: Option<Vec<u8>>,
}

#[derive(Default)]
struct Slot {
    latest: Option<Packet>,
    closed: bool,
}

#[derive(Clone)]
pub(crate) struct MediaTx {
    slot: Arc<Mutex<Slot>>,
    wake: Sender<()>,
}

pub(crate) struct MediaRx {
    slot: Arc<Mutex<Slot>>,
    pub(crate) wake: Receiver<()>,
    current: Option<Packet>,
    offset: usize,
}

pub(crate) fn mailbox() -> (MediaTx, MediaRx) {
    let slot = Arc::new(Mutex::new(Slot::default()));
    let (send, recv) = bounded(1);
    (
        MediaTx {
            slot: slot.clone(),
            wake: send,
        },
        MediaRx {
            slot,
            wake: recv,
            current: None,
            offset: 0,
        },
    )
}

impl MediaTx {
    pub(crate) fn frame(&self, stream: &Arc<Stream>, id: u32, frame: Frame) -> Result<()> {
        ensure!(
            !frame.jpeg.is_empty() && frame.jpeg.len() <= MAX_FRAME,
            "画面尺寸过大"
        );
        self.offer(stream, id, frame.x, frame.y, Some(frame.jpeg))
    }

    #[cfg(any(windows, test))]
    pub(crate) fn pulse(&self, stream: &Arc<Stream>, id: u32, x: u16, y: u16) -> Result<()> {
        self.offer(stream, id, x, y, None)
    }

    fn offer(
        &self,
        stream: &Arc<Stream>,
        id: u32,
        x: u16,
        y: u16,
        jpeg: Option<Vec<u8>>,
    ) -> Result<()> {
        let mut slot = self.slot.lock().unwrap();
        if stream.stopped() {
            return Ok(());
        }
        ensure!(!slot.closed, "画面通道已关闭");
        if let Some(pending) = slot
            .latest
            .as_mut()
            .filter(|p| jpeg.is_none() && p.id == id && Arc::ptr_eq(&p.stream, stream))
        {
            // The cursor belongs to the latest image, not a replacement for it.
            (pending.x, pending.y) = (x, y);
        } else {
            slot.latest = Some(Packet {
                stream: stream.clone(),
                id,
                x,
                y,
                jpeg,
            });
        }
        ensure!(
            !matches!(self.wake.try_send(()), Err(TrySendError::Disconnected(()))),
            "画面通道已关闭"
        );
        Ok(())
    }
}

pub(crate) struct Part<'a> {
    pub(crate) id: u32,
    pub(crate) x: u16,
    pub(crate) y: u16,
    pub(crate) image: Option<ImagePart<'a>>,
}

pub(crate) struct ImagePart<'a> {
    pub(crate) first: bool,
    pub(crate) last: bool,
    pub(crate) bytes: &'a [u8],
}

impl MediaRx {
    pub(crate) fn ready(&mut self) -> bool {
        if self.current.as_ref().is_some_and(|p| !p.stream.stopped()) {
            return true;
        }
        self.current = self
            .slot
            .lock()
            .unwrap()
            .latest
            .take()
            .filter(|p| !p.stream.stopped());
        self.offset = 0;
        self.current.is_some()
    }

    pub(crate) fn part(&self) -> Option<Part<'_>> {
        let p = self.current.as_ref().filter(|p| !p.stream.stopped())?;
        let image = p.jpeg.as_ref().map(|jpeg| {
            let end = (self.offset + FRAGMENT).min(jpeg.len());
            ImagePart {
                first: self.offset == 0,
                last: jpeg.len() == end,
                bytes: &jpeg[self.offset..end],
            }
        });
        Some(Part {
            id: p.id,
            x: p.x,
            y: p.y,
            image,
        })
    }

    pub(crate) fn written(&mut self) {
        if let Some(p) = &self.current {
            if let Some(jpeg) = &p.jpeg {
                self.offset += FRAGMENT;
                if self.offset < jpeg.len() {
                    return;
                }
                // A cursor heartbeat or incomplete JPEG does not refresh touch permission.
                *p.stream.written.lock().unwrap() = Some(Instant::now());
            }
        }
        self.current = None;
    }
}

impl Drop for MediaRx {
    fn drop(&mut self) {
        let mut slot = self.slot.lock().unwrap();
        slot.closed = true;
        slot.latest = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(bytes: usize, generation: u8) -> Frame {
        Frame {
            jpeg: vec![generation; bytes],
            x: generation.into(),
            y: 0,
        }
    }

    #[test]
    fn newest_unsent_image_wins_but_started_image_finishes() -> Result<()> {
        let (tx, mut rx) = mailbox();
        let stream = Arc::new(Stream::default());
        let first = image(FRAGMENT + 7, 0);
        let original = first.jpeg.as_ptr();
        tx.frame(&stream, 1, first)?;
        assert!(rx.ready());
        let first = rx.part().unwrap().image.unwrap();
        assert!(first.first && !first.last);
        assert_eq!(first.bytes.as_ptr(), original, "fragment borrows the JPEG");
        rx.written();
        assert!(stream.last_written().is_none());

        // Simulate a writer stalled while the screen produces 120 new frames.
        for generation in 1..=120 {
            tx.frame(&stream, 1, image(FRAGMENT + 3, generation))?;
        }
        tx.pulse(&stream, 1, 600, 700)?;
        assert_eq!(rx.wake.len(), 1, "wakeups do not accumulate per frame");
        assert!(rx.ready());
        let last = rx.part().unwrap().image.unwrap();
        assert!(!last.first && last.last);
        assert_eq!(last.bytes, &[0; 7]);
        rx.written();
        assert!(stream.last_written().is_some());

        assert!(rx.ready());
        let newest = rx.part().unwrap();
        assert_eq!((newest.x, newest.y), (600, 700));
        assert_eq!(newest.image.unwrap().bytes, vec![120; FRAGMENT]);
        rx.written();
        assert!(rx.ready());
        let rest = rx.part().unwrap().image.unwrap();
        assert!(rest.last);
        assert_eq!(rest.bytes, &[120; 3]);
        rx.written();
        assert!(!rx.ready());
        Ok(())
    }

    #[test]
    fn cancellation_discards_partial_image_and_late_old_updates() -> Result<()> {
        let (tx, mut rx) = mailbox();
        let first = Arc::new(Stream::default());
        let second = Arc::new(Stream::default());
        tx.frame(&first, 1, image(FRAGMENT + 7, 1))?;
        assert!(rx.ready());
        rx.written();
        first.stop();
        assert!(rx.part().is_none());
        tx.frame(&second, 3, image(20, 3))?;
        tx.pulse(&first, 1, 99, 99)?;
        tx.frame(&first, 1, image(20, 1))?;
        assert!(rx.ready());
        let new_image = rx.part().unwrap();
        assert_eq!(new_image.id, 3);
        assert!(new_image.image.unwrap().first);
        rx.written();
        assert!(!rx.ready());
        assert!(first.last_written().is_none());
        assert!(second.last_written().is_some());
        let timestamp = second.last_written();
        tx.pulse(&second, 3, 10, 10)?;
        assert!(rx.ready());
        assert!(rx.part().unwrap().image.is_none());
        rx.written();
        assert_eq!(second.last_written(), timestamp);
        drop(rx);
        assert!(tx.frame(&second, 3, image(20, 3)).is_err());
        Ok(())
    }
}
