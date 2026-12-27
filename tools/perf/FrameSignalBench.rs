//! CLI-only synthetic latency test. No Android device or imagery.
#[path = "../../android/native/src/frame_signal.rs"]
mod frame_signal;

use frame_signal::Pulse;
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    thread,
    time::{Duration, Instant},
};

fn main() {
    const N: usize = 24;
    const PERIOD: Duration = Duration::from_millis(167);
    const CAP: Duration = Duration::from_millis(130);
    let signal = Pulse::new();
    let ticket = signal.begin();
    let poll_slot = Mutex::new(None::<Instant>);
    let event_slot = Mutex::new(None::<Instant>);
    let done = AtomicBool::new(false);
    let (poll, event) = thread::scope(|s| {
        let poll = s.spawn(|| {
            let mut delays = vec![];
            let mut next = Instant::now();
            while !done.load(Ordering::Acquire) || poll_slot.lock().unwrap().is_some() {
                if let Some(t) = poll_slot.lock().unwrap().take() {
                    delays.push(t.elapsed());
                }
                next += CAP;
                thread::sleep(next.saturating_duration_since(Instant::now()));
            }
            delays
        });
        let event = s.spawn(|| {
            let mut delays = vec![];
            for _ in 0..N {
                let until = Instant::now() + Duration::from_secs(2);
                loop {
                    let Some(seen) = signal.revision(ticket) else {
                        return delays;
                    };
                    if let Some(t) = signal
                        .pop(ticket, &mut event_slot.lock().unwrap())
                        .flatten()
                    {
                        delays.push(t.elapsed());
                        thread::sleep(CAP);
                        break;
                    }
                    if !signal.wait_after(ticket, seen, until) {
                        return delays;
                    }
                }
            }
            delays
        });
        let first = Instant::now() + Duration::from_millis(50);
        for i in 0..N {
            thread::sleep((first + PERIOD * i as u32).saturating_duration_since(Instant::now()));
            let arrival = Instant::now();
            *poll_slot.lock().unwrap() = Some(arrival);
            *event_slot.lock().unwrap() = Some(arrival);
            signal.posted();
        }
        done.store(true, Ordering::Release);
        let results = (poll.join().unwrap(), event.join().unwrap());
        signal.end(Some(ticket));
        results
    });
    assert!(!poll.is_empty() && !event.is_empty());
    for (name, mut delays) in [("130 ms polling", poll), ("mailbox wakeup", event)] {
        delays.sort_unstable();
        let n = delays.len();
        let ms = |i: usize| delays[i].as_secs_f64() * 1000.0;
        println!(
            "{name:16} ({n}/{N}): p50 {:6.3} ms, p95 {:6.3} ms",
            ms(n / 2),
            ms((95 * n).div_ceil(100) - 1)
        );
    }
}
