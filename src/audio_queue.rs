//! Small non-blocking media lane: queued audio may be dropped, never retransmitted.
//! Control messages must use the separate prioritized protocol lane.
use crossbeam_channel::{bounded, Receiver, Sender};
use std::{
    collections::VecDeque,
    sync::{
        atomic::{AtomicU8, Ordering},
        Arc, Mutex,
    },
};
use zeroize::Zeroizing;

pub(crate) const PACKET_BYTES: usize = 1920; // 10 ms @ 48 kHz, stereo signed 16-bit PCM
const PENDING: usize = 3;

#[derive(Default)]
pub(crate) struct Stream(AtomicU8);

impl Stream {
    pub(crate) fn enable(&self) {
        // A stopped generation cannot be re-armed by a stale notification.
        let _ = self
            .0
            .compare_exchange(0, 1, Ordering::AcqRel, Ordering::Relaxed);
    }

    pub(crate) fn stop(&self) {
        self.0.store(2, Ordering::Release);
    }

    pub(crate) fn active(&self) -> bool {
        self.0.load(Ordering::Acquire) == 1
    }
}

pub(crate) struct Packet {
    pub(crate) stream: Arc<Stream>,
    pub(crate) id: u32,
    pub(crate) data: Zeroizing<Vec<u8>>,
}

#[derive(Default)]
struct Pending {
    packets: VecDeque<Packet>,
    closed: bool,
}

#[derive(Clone)]
pub(crate) struct MediaTx {
    pending: Arc<Mutex<Pending>>,
    wake: Sender<()>,
}

pub(crate) struct MediaRx {
    pending: Arc<Mutex<Pending>>,
    pub(crate) wake: Receiver<()>,
}

pub(crate) fn mailbox() -> (MediaTx, MediaRx) {
    let (signal, wake) = bounded(1);
    let pending = Arc::new(Mutex::new(Pending::default()));
    (
        MediaTx {
            pending: pending.clone(),
            wake: signal,
        },
        MediaRx { pending, wake },
    )
}

impl MediaTx {
    pub(crate) fn offer(&self, stream: &Arc<Stream>, id: u32, data: Vec<u8>) -> bool {
        let data = Zeroizing::new(data);
        if data.len() != PACKET_BYTES || !stream.active() {
            return false;
        }
        let mut pending = self.pending.lock().unwrap();
        if pending.closed || !stream.active() {
            return false;
        }
        if pending.packets.len() == PENDING {
            pending.packets.pop_front();
        }
        pending.packets.push_back(Packet {
            stream: stream.clone(),
            id,
            data,
        });
        let _ = self.wake.try_send(());
        true
    }
}

impl MediaRx {
    pub(crate) fn next(&self) -> Option<Packet> {
        let mut pending = self.pending.lock().unwrap();
        while let Some(packet) = pending.packets.pop_front() {
            if packet.stream.active() {
                return Some(packet);
            }
        }
        None
    }
}

impl Drop for MediaRx {
    fn drop(&mut self) {
        let mut pending = self.pending.lock().unwrap();
        pending.closed = true;
        pending.packets.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_lane_refuses_unarmed_streams_and_drops_oldest_unsent_only() {
        let (tx, rx) = mailbox();
        let stream = Arc::<Stream>::default();
        assert!(!tx.offer(&stream, 42, vec![0; PACKET_BYTES]));
        stream.enable();
        assert!(!tx.offer(&stream, 42, vec![0; PACKET_BYTES + 1]));
        for n in 0..5 {
            assert!(tx.offer(&stream, 42, vec![n; PACKET_BYTES]));
        }
        assert!(rx.wake.try_recv().is_ok());
        for n in 2..5 {
            let packet = rx.next().unwrap();
            assert_eq!(packet.id, 42);
            assert_eq!(*packet.data, [n; PACKET_BYTES]);
        }
        assert!(rx.next().is_none());
    }

    #[test]
    fn stopped_audio_generation_is_not_read_and_cannot_be_restarted() {
        let (tx, rx) = mailbox();
        let old = Arc::<Stream>::default();
        old.enable();
        assert!(tx.offer(&old, 42, vec![1; PACKET_BYTES]));
        old.stop();
        old.enable();
        assert!(!tx.offer(&old, 42, vec![1; PACKET_BYTES]));
        let new = Arc::<Stream>::default();
        new.enable();
        assert!(tx.offer(&new, 43, vec![2; PACKET_BYTES]));
        assert_eq!(rx.next().unwrap().id, 43);
        assert!(rx.next().is_none());
        drop(rx);
        assert!(!tx.offer(&new, 43, vec![2; PACKET_BYTES]));
    }
}
