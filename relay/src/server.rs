use super::*;
use std::{
    collections::HashMap,
    net::{Shutdown, TcpListener},
    sync::{mpsc, Arc, Mutex},
    thread,
};

const AUTH_SLOTS: usize = 16;
const IDLE: Duration = Duration::from_secs(600);
pub const DEFAULT_ROOMS: usize = 16;
pub const MAX_ROOMS: usize = 64;

struct Peer {
    link: TcpStream,
    room: Room,
    initiator: bool,
    since: Instant,
}

impl Peer {
    fn authenticate(mut link: TcpStream, key: &Key) -> Result<Self> {
        prepare(&link)?;
        let deadline = Instant::now() + AUTH;
        let running = AtomicBool::new(false);
        let mut hello: Hello = [0; 37];
        receive(&link, &mut hello, deadline, &running)?;
        ensure!(hello[4] < 2, "bad role");
        let room = if hello.starts_with(ID_MAGIC) {
            let id = u32::from_be_bytes(hello[5..9].try_into()?);
            ensure!(id < 1_000_000_000, "bad ID");
            Some(id)
        } else {
            ensure!(hello.starts_with(MAGIC), "bad hello");
            None
        };
        let mut nonce = [0; 32];
        random(&mut nonce)?;
        let mac = proof(key, b"server", &hello, &nonce)
            .finalize()
            .into_bytes();
        link.write_all(&nonce)?;
        link.write_all(&mac)?;
        let mut reply = [0; 32];
        receive(&link, &mut reply, deadline, &running)?;
        proof(key, b"client", &hello, &nonce)
            .verify_slice(&reply)
            .map_err(|_| anyhow::anyhow!("bad proof"))?;
        link.set_nonblocking(true)?;
        Ok(Self {
            link,
            room,
            initiator: hello[4] == 1,
            since: Instant::now(),
        })
    }

    fn waiting(&mut self) -> bool {
        if self.since.elapsed() >= WAIT {
            let _ = self.link.write_all(&[EXPIRED]);
            return false;
        }
        // Waiting clients must send nothing until READY. Discard EOF and early data.
        matches!(self.link.peek(&mut [0]), Err(e) if e.kind() == ErrorKind::WouldBlock)
    }
}

fn pump(mut from: &TcpStream, mut to: &TcpStream, last_io: &Mutex<Instant>) {
    let mut buffer = [0; 64 * 1024];
    loop {
        match from.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => {
                *last_io.lock().unwrap() = Instant::now();
                if to.write_all(&buffer[..n]).is_err() {
                    break;
                }
            }
            Err(e)
                if matches!(
                    e.kind(),
                    ErrorKind::TimedOut | ErrorKind::WouldBlock | ErrorKind::Interrupted
                ) =>
            {
                // An uninterrupted one-way file transfer is not an idle connection.
                if last_io.lock().unwrap().elapsed() >= IDLE {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    let _ = from.shutdown(Shutdown::Both);
    let _ = to.shutdown(Shutdown::Both);
}

fn bridge(mut a: TcpStream, mut b: TcpStream) -> Result<()> {
    for link in [&mut a, &mut b] {
        link.set_nonblocking(false)?;
        link.set_read_timeout(Some(Duration::from_secs(2)))?;
        link.set_write_timeout(Some(Duration::from_secs(30)))?;
        link.write_all(&[READY])?;
    }
    let last_io = Mutex::new(Instant::now());
    thread::scope(|scope| {
        scope.spawn(|| pump(&a, &b, &last_io));
        pump(&b, &a, &last_io);
    });
    Ok(())
}

/// Serve one private pair per room. Setting stop prevents further admissions;
/// already paired streams may continue until disconnected.
pub fn serve(listener: TcpListener, secret: &str, stop: &AtomicBool) -> Result<()> {
    serve_with_limit(listener, secret, stop, DEFAULT_ROOMS)
}

/// Pending and actively bridged rooms both count towards the bound.
pub fn serve_with_limit(
    listener: TcpListener,
    secret: &str,
    stop: &AtomicBool,
    limit: usize,
) -> Result<()> {
    ensure!((1..=MAX_ROOMS).contains(&limit), "中继房间数应为 1–64");
    let key = parse_key(secret)?;
    listener.set_nonblocking(true)?;
    let (tx, rx) = mpsc::sync_channel(AUTH_SLOTS);
    let workers = Arc::new(());
    let mut pending: HashMap<Room, Peer> = HashMap::new();
    let mut active: HashMap<Room, thread::JoinHandle<()>> = HashMap::new();
    while !stop.load(Ordering::Relaxed) {
        // Only the acceptor creates permits, each worker drops its permit on exit.
        for _ in 0..AUTH_SLOTS {
            let socket = match listener.accept() {
                Ok((socket, _)) => socket,
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e)
                    if matches!(
                        e.kind(),
                        ErrorKind::Interrupted
                            | ErrorKind::ConnectionAborted
                            | ErrorKind::ConnectionReset
                    ) =>
                {
                    continue
                }
                Err(e) => return Err(e.into()),
            };
            if Arc::strong_count(&workers) > AUTH_SLOTS {
                continue;
            }
            let permit = Arc::clone(&workers);
            let authenticated = tx.clone();
            thread::spawn(move || {
                let _permit = permit;
                if let Ok(peer) = Peer::authenticate(socket, &key) {
                    let _ = authenticated.try_send(peer);
                }
            });
        }
        let incoming = rx.recv_timeout(Duration::from_millis(50));
        pending.retain(|_, peer| peer.waiting());
        active.retain(|_, job| !job.is_finished());
        let Ok(mut peer) = incoming else { continue };
        let room = peer.room;
        if active.contains_key(&room)
            || pending
                .get(&room)
                .is_some_and(|w| w.initiator == peer.initiator)
        {
            let _ = peer.link.write_all(&[BUSY]);
        } else if let Some(other) = pending.remove(&room) {
            active.insert(
                room,
                thread::spawn(move || {
                    let _ = bridge(other.link, peer.link);
                }),
            );
        } else if pending.len() + active.len() >= limit {
            let _ = peer.link.write_all(&[FULL]);
        } else {
            pending.insert(room, peer);
        }
    }
    Ok(())
}
