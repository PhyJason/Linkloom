use linkloom_relay::{generate_secret, rendezvous, rendezvous_id, serve, serve_with_limit};
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
    time::Duration,
};

struct LocalRelay {
    address: String,
    key: String,
    stop: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}

impl LocalRelay {
    fn start() -> Self {
        Self::with_limit(None)
    }
    fn with_limit(limit: Option<usize>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let key = generate_secret().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let cancel = Arc::clone(&stop);
        let secret = key.clone();
        let thread = Some(thread::spawn(move || {
            match limit {
                Some(n) => serve_with_limit(listener, &secret, &cancel, n),
                None => serve(listener, &secret, &cancel),
            }
            .unwrap()
        }));
        Self {
            address,
            key,
            stop,
            thread,
        }
    }

    fn connect(&self, initiator: bool) -> anyhow::Result<TcpStream> {
        rendezvous(&self.address, &self.key, initiator, &self.stop)
    }
    fn join_room(&self, id: &str, initiator: bool) -> anyhow::Result<TcpStream> {
        rendezvous_id(&self.address, &self.key, initiator, &self.stop, id)
    }
    fn bounded(&self, run: impl FnOnce()) {
        let (done, rx) = std::sync::mpsc::channel();
        thread::scope(|scope| {
            scope.spawn(move || {
                if rx.recv_timeout(Duration::from_secs(5)).is_err() {
                    self.stop.store(true, Ordering::Relaxed);
                }
            });
            run();
            let _ = done.send(());
        });
    }
}

impl Drop for LocalRelay {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.thread.take().unwrap().join().unwrap();
    }
}

#[test]
fn duplex_and_single_pair_limit() {
    let server = LocalRelay::start();
    let (mut a, mut b) = thread::scope(|scope| {
        let handle = scope.spawn(|| server.connect(true).unwrap());
        (server.connect(false).unwrap(), handle.join().unwrap())
    });
    assert!(a.read_timeout().unwrap().is_none());
    assert!(b.write_timeout().unwrap().is_none());
    for sock in [&a, &b] {
        sock.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        sock.set_write_timeout(Some(Duration::from_secs(3)))
            .unwrap();
    }
    assert!(server
        .connect(true)
        .unwrap_err()
        .to_string()
        .contains("已有连接"));
    let payload = vec![0xD3; 2 * 1024 * 1024 + 371];
    let mut received = vec![0; payload.len()];
    thread::scope(|scope| {
        scope.spawn(|| a.write_all(&payload).unwrap());
        b.read_exact(&mut received).unwrap();
    });
    assert_eq!(payload, received);
    b.write_all(b"ack").unwrap();
    let mut ack = [0; 3];
    a.read_exact(&mut ack).unwrap();
    assert_eq!(&ack, b"ack");
}

#[test]
fn reject_bad_credentials() {
    let server = LocalRelay::start();
    let wrong = generate_secret().unwrap();
    let result = rendezvous(&server.address, &wrong, false, &server.stop);
    assert!(result.unwrap_err().to_string().contains("身份验证失败"));
    let bad = rendezvous(&server.address, "123456", true, &server.stop);
    assert!(bad.unwrap_err().to_string().contains("32 位"));
}

#[test]
fn cancellation_while_waiting() {
    let server = LocalRelay::start();
    let cancel = AtomicBool::new(false);
    thread::scope(|scope| {
        scope.spawn(|| {
            thread::sleep(Duration::from_millis(200));
            cancel.store(true, Ordering::Relaxed);
        });
        let result = rendezvous(&server.address, &server.key, true, &cancel);
        assert!(result.unwrap_err().to_string().contains("已取消"));
    });
}

#[test]
fn validates_id_before_connecting() {
    for invalid in [
        "",
        "12345678",
        "1234567890",
        "12345-789",
        "+12345678",
        "12345678 ",
        "１２３",
    ] {
        let e =
            rendezvous_id("127.0.0.1:0", "", false, &AtomicBool::new(false), invalid).unwrap_err();
        assert!(e.to_string().contains("ID"));
    }
}

#[test]
fn rooms_rendezvous_independently_and_coexist_with_legacy() {
    let server = LocalRelay::start();
    server.bounded(|| {
        thread::scope(|scope| {
            let a = scope.spawn(|| server.join_room("000000000", true).unwrap());
            let b = scope.spawn(|| server.join_room("999999999", false).unwrap());
            let c = scope.spawn(|| server.connect(false).unwrap());
            let room_b = server.join_room("999999999", true).unwrap();
            let legacy = server.connect(true).unwrap();
            let room_a = server.join_room("000000000", false).unwrap();
            for (mut s, mut t, tag) in [
                (room_a, a.join().unwrap(), 1),
                (room_b, b.join().unwrap(), 2),
                (legacy, c.join().unwrap(), 3),
            ] {
                t.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
                s.write_all(&[tag]).unwrap();
                let mut byte = [0];
                t.read_exact(&mut byte).unwrap();
                assert_eq!(byte, [tag]);
            }
        })
    });
}

#[test]
fn room_limit_and_release_after_disconnect() {
    let server = LocalRelay::with_limit(Some(1));
    server.bounded(|| {
        let (a, b) = thread::scope(|scope| {
            let h = scope.spawn(|| server.join_room("123456789", true).unwrap());
            (
                server.join_room("123456789", false).unwrap(),
                h.join().unwrap(),
            )
        });
        assert!(server
            .join_room("123456789", false)
            .unwrap_err()
            .to_string()
            .contains("已有连接"));
        assert!(server
            .join_room("123456780", true)
            .unwrap_err()
            .to_string()
            .contains("房间已满"));
        drop((a, b));
        thread::scope(|scope| {
            let retry = |dial| loop {
                match server.join_room("123456780", dial) {
                    Ok(socket) => return socket,
                    Err(e) if e.to_string().contains("房间已满") => {
                        thread::sleep(Duration::from_millis(50))
                    }
                    Err(e) => panic!("{e}"),
                }
            };
            let h = scope.spawn(move || retry(true));
            let _s = retry(false);
            h.join().unwrap();
        });
    });
}

#[test]
fn wrong_id_relay_credential_rejected() {
    let server = LocalRelay::start();
    let e = rendezvous_id(
        &server.address,
        &generate_secret().unwrap(),
        false,
        &server.stop,
        "000000001",
    )
    .unwrap_err();
    assert!(e.to_string().contains("身份验证失败"));
}
