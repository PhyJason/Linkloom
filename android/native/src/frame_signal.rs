//! Wake an Android decoder when its single-frame mailbox changes.
//! The short signal lock never covers model traversal, JNI or decoding.
use std::{
    sync::{Condvar, Mutex},
    time::Instant,
};

struct State {
    next: i64,
    ticket: i64,
    revision: u64,
}

pub(crate) struct Pulse {
    state: Mutex<State>,
    changed: Condvar,
}

impl Pulse {
    pub(crate) const fn new() -> Self {
        Self {
            state: Mutex::new(State {
                next: 0,
                ticket: 0,
                revision: 0,
            }),
            changed: Condvar::new(),
        }
    }

    pub(crate) fn begin(&self) -> i64 {
        let mut state = self.state.lock().unwrap();
        state.next = state.next.checked_add(1).expect("viewer ticket exhausted");
        state.ticket = state.next;
        self.changed.notify_all();
        state.ticket
    }

    pub(crate) fn end(&self, ticket: Option<i64>) {
        let mut state = self.state.lock().unwrap();
        if ticket.is_none_or(|i| i == state.ticket) {
            state.ticket = 0;
            self.changed.notify_all();
        }
    }

    pub(crate) fn posted(&self) {
        let mut state = self.state.lock().unwrap();
        if state.ticket != 0 {
            state.revision = state.revision.wrapping_add(1);
            self.changed.notify_all();
        }
    }

    pub(crate) fn revision(&self, ticket: i64) -> Option<u64> {
        let state = self.state.lock().unwrap();
        (ticket > 0 && state.ticket == ticket).then_some(state.revision)
    }

    pub(crate) fn pop<T>(&self, ticket: i64, slot: &mut Option<T>) -> Option<Option<T>> {
        let state = self.state.lock().unwrap();
        // Never let an old Activity steal the next Activity's frame.
        (ticket > 0 && ticket == state.ticket).then(|| slot.take())
    }

    pub(crate) fn wait_after(&self, ticket: i64, revision: u64, deadline: Instant) -> bool {
        let mut state = self.state.lock().unwrap();
        while ticket > 0 && state.ticket == ticket && state.revision == revision {
            let Some(wait) = deadline.checked_duration_since(Instant::now()) else {
                return false;
            };
            state = self.changed.wait_timeout(state, wait).unwrap().0;
        }
        ticket > 0 && state.ticket == ticket
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::mpsc, thread, time::Duration};

    #[test]
    fn dispatch_generation_and_latest_slot() {
        let pulse = Pulse::new();
        let old = pulse.begin();
        let seen = pulse.revision(old).unwrap();
        let current = pulse.begin();
        pulse.end(Some(old));
        let deadline = Instant::now() + Duration::from_secs(1);
        assert!(!pulse.wait_after(old, seen, deadline));
        let mut slot = Some("newest");
        assert_eq!(pulse.pop(old, &mut slot), None);
        let seen = pulse.revision(current).unwrap();
        pulse.posted(); // publishing before the worker sleeps must not lose the wakeup
        assert!(pulse.wait_after(current, seen, deadline));
        assert_eq!(pulse.pop(current, &mut slot), Some(Some("newest")));
        assert_eq!(pulse.pop(current, &mut slot), Some(None));
        pulse.end(None);
        assert_eq!(pulse.revision(current), None);
    }

    #[test]
    fn notification_stop_and_timeout() {
        let pulse = Pulse::new();
        let current = pulse.begin();
        for stopped in [false, true] {
            let seen = pulse.revision(current).unwrap();
            let (tx, rx) = mpsc::channel();
            let (start, armed) = mpsc::channel();
            thread::scope(|s| {
                let pulse_ref = &pulse;
                s.spawn(move || {
                    start.send(()).unwrap();
                    let ready = pulse_ref.wait_after(
                        current,
                        seen,
                        Instant::now() + Duration::from_secs(5),
                    );
                    tx.send(ready).unwrap();
                });
                armed.recv_timeout(Duration::from_secs(1)).unwrap();
                if stopped {
                    pulse.end(Some(current));
                } else {
                    pulse.posted();
                }
                assert_eq!(rx.recv_timeout(Duration::from_secs(1)).unwrap(), !stopped);
            });
        }
        let next = pulse.begin();
        let seen = pulse.revision(next).unwrap();
        assert!(!pulse.wait_after(next, seen, Instant::now() + Duration::from_millis(5)));
    }
}
