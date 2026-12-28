//! Noise protects control, input, text, names and final file digests in BOTH modes.
//! Only bulk file chunks can use the explicitly negotiated direct clear channel.
use crate::{files::Item, input::InputEvent};
use anyhow::{ensure, Context, Result};
use crossbeam_channel::{bounded, Receiver, Sender};
use serde::{Deserialize, Serialize};
use std::{
    io::{Read, Write},
    net::{Shutdown, TcpStream},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
use zeroize::{Zeroize, Zeroizing};

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Gesture {
    pub x: u16,
    pub y: u16,
    pub to_x: u16,
    pub to_y: u16,
    pub ms: u16,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Navigation {
    Home,
    Back,
}

#[cfg(any(test, target_os = "android"))]
#[derive(Serialize)]
#[serde(untagged)]
pub enum PhoneInput {
    Gesture(Gesture),
    Navigate { nav: Navigation },
}

#[derive(Serialize, Deserialize, Debug)]
pub enum Msg {
    Hello(String, bool, bool),
    Invite(String, String),
    Granted,
    Capabilities(crate::features::Capabilities),
    Chat(String),
    Shelf(u32, Vec<Item>),
    Fetch(u32, u32, u16),
    FetchResult(u32, bool),
    Displays(u32, Vec<String>, u8),
    SwitchDisplay(u32, u32, u8),
    Quality(u32, crate::video::Quality),
    ConfirmUdp,
    UdpOffer(Option<linkloom_nat::Offer>, Option<[u8; 32]>),
    UdpReady(bool),
    #[serde(skip)]
    Flush(Sender<()>),
    Clip(bool),
    Text(String),
    ClipboardFiles(u32, Vec<Item>),
    Return(u32),
    Confirm,
    Ping,
    Offer(u32, Vec<Item>),
    Accept(u32),
    End(u32, [u8; 32]),
    Saved(u32),
    Cancel(u32),
    Control(u32, String),
    Allow(u32),
    PhoneAllow(u32, bool),
    Touch(u32, Gesture),
    Navigate(u32, Navigation),
    Event(u32, InputEvent),
    // Screen fragments always go through Noise, including on clear file links.
    #[serde(skip)]
    Picture {
        // A local cancellation flag only; never part of the on-wire format.
        stop: Option<Arc<std::sync::atomic::AtomicBool>>,
        id: u32,
        first: bool,
        last: bool,
        x: u16,
        y: u16,
        data: Vec<u8>,
    },
    // Ordered behind the most recent JPEG in the bulk queue. No image bytes.
    #[serde(skip)]
    FramePulse {
        stop: Option<Arc<std::sync::atomic::AtomicBool>>,
        id: u32,
        x: u16,
        y: u16,
    },
    Stop(u32),
    #[serde(skip)]
    Chunk(u32, Vec<u8>),
}

fn has_pairing_secret(msg: &Msg) -> bool {
    matches!(msg, Msg::Invite(..) | Msg::UdpOffer(..))
}

fn encode(msg: &Msg, mut dst: &mut [u8]) -> Result<usize> {
    let size = dst.len();
    if let Msg::Chunk(id, bytes) = msg {
        dst.write_all(&[0])?;
        dst.write_all(&id.to_be_bytes())?;
        dst.write_all(bytes)?;
    } else if let Msg::Picture {
        id,
        first,
        last,
        x,
        y,
        data,
        ..
    } = msg
    {
        ensure!((1..=60000).contains(&data.len()), "画面分块过大");
        dst.write_all(&[2, u8::from(*first) | (u8::from(*last) << 1)])?;
        dst.write_all(&id.to_be_bytes())?;
        dst.write_all(&x.to_be_bytes())?;
        dst.write_all(&y.to_be_bytes())?;
        dst.write_all(data)?;
    } else if let Msg::FramePulse { id, x, y, .. } = msg {
        dst.write_all(&[3])?;
        dst.write_all(&id.to_be_bytes())?;
        dst.write_all(&x.to_be_bytes())?;
        dst.write_all(&y.to_be_bytes())?;
    } else {
        serde_json::to_writer(&mut dst, msg)?;
    }
    Ok(size - dst.len())
}
fn decode(b: &[u8]) -> Result<Msg> {
    if b.first() == Some(&0) {
        ensure!((6..=61445).contains(&b.len()), "无效数据块");
        Ok(Msg::Chunk(
            u32::from_be_bytes(b[1..5].try_into()?),
            b[5..].to_vec(),
        ))
    } else if b.first() == Some(&2) {
        ensure!((11..=60010).contains(&b.len()) && b[1] <= 3, "画面片段错误");
        Ok(Msg::Picture {
            stop: None,
            id: u32::from_be_bytes(b[2..6].try_into()?),
            first: b[1] & 1 != 0,
            last: b[1] & 2 != 0,
            x: u16::from_be_bytes(b[6..8].try_into()?),
            y: u16::from_be_bytes(b[8..10].try_into()?),
            data: b[10..].to_vec(),
        })
    } else if b.first() == Some(&3) {
        ensure!(b.len() == 9, "画面心跳长度无效");
        Ok(Msg::FramePulse {
            stop: None,
            id: u32::from_be_bytes(b[1..5].try_into()?),
            x: u16::from_be_bytes(b[5..7].try_into()?),
            y: u16::from_be_bytes(b[7..9].try_into()?),
        })
    } else {
        Ok(serde_json::from_slice(b)?)
    }
}

fn frame(b: &mut [u8], mut exact: impl FnMut(&mut [u8]) -> Result<()>) -> Result<usize> {
    let mut h = [0u8; 2];
    exact(&mut h)?;
    let n = u16::from_be_bytes(h) as usize;
    ensure!(n > 0 && n <= b.len(), "协议版本或消息长度不符");
    exact(&mut b[..n])?;
    Ok(n)
}
fn read_handshake(s: &mut TcpStream, b: &mut [u8], deadline: Instant) -> Result<usize> {
    // During the handshake each read spends the same finite time budget.
    frame(b, |mut dst| {
        while !dst.is_empty() {
            s.set_read_timeout(Some(
                deadline
                    .checked_duration_since(Instant::now())
                    .context("握手超时")?,
            ))?;
            let n = s.read(dst)?;
            ensure!(n > 0, "握手中断");
            dst = &mut dst[n..];
        }
        Ok(())
    })
}
fn read_frame(s: &mut impl Read, b: &mut [u8]) -> Result<usize> {
    frame(b, |buf| Ok(s.read_exact(buf)?))
}
fn write_frame(s: &mut impl Write, b: &mut [u8], n: usize) -> Result<()> {
    b[..2].copy_from_slice(&u16::try_from(n)?.to_be_bytes());
    Ok(s.write_all(&b[..n + 2])?)
}

pub struct Wire {
    pub code: String,
    pub tx: Sender<Msg>,
    pub rx: Receiver<Msg>,
    control: Sender<Msg>,
    close: Arc<dyn Fn() + Send + Sync>,
}
impl Drop for Wire {
    fn drop(&mut self) {
        (self.close)();
    }
}
fn handshake(dial: bool, prologue: &[u8]) -> Result<snow::HandshakeState> {
    let b = snow::Builder::new("Noise_XX_25519_ChaChaPoly_BLAKE2s".parse()?);
    let key = b.generate_keypair()?;
    let b = b.local_private_key(&key.private)?.prologue(prologue)?;
    Ok(if dial {
        b.build_initiator()?
    } else {
        b.build_responder()?
    })
}
impl Wire {
    #[cfg(test)]
    pub fn open(socket: TcpStream, dial: bool) -> Result<Self> {
        Self::connect(socket, dial, true)
    }
    pub fn connect(mut socket: TcpStream, dial: bool, encrypted: bool) -> Result<Self> {
        // The discovery worker accepts from a nonblocking listener. The
        // connection's own worker uses blocking I/O with bounded timeouts.
        socket.set_nonblocking(false)?;
        socket.set_nodelay(true)?;
        let deadline = Instant::now() + Duration::from_secs(6);
        let mut noise = handshake(dial, b"linkloom/v2")?;
        let mut buf = [0; 258];
        for step in 0..3 {
            if (step % 2 == 0) == dial {
                let n = noise.write_message(&[], &mut buf[2..])?;
                socket.set_write_timeout(Some(
                    deadline
                        .checked_duration_since(Instant::now())
                        .context("握手超时")?,
                ))?;
                write_frame(&mut socket, &mut buf, n)?;
            } else {
                let n = read_handshake(&mut socket, &mut buf, deadline)?;
                ensure!(noise.read_message(&buf[..n], &mut [])? == 0, "意外握手数据");
            }
        }
        socket.set_read_timeout(Some(Duration::from_secs(6)))?;
        socket.set_write_timeout(Some(Duration::from_secs(6)))?;
        let rd = socket.try_clone()?;
        let wr = socket.try_clone()?;
        Self::established(
            noise,
            rd,
            wr,
            Arc::new(move || {
                let _ = socket.shutdown(Shutdown::Both);
            }),
            encrypted,
        )
    }
    pub fn udp(path: linkloom_nat::Path, dial: bool) -> Result<Self> {
        let (mut rd, mut wr, close) = path.split();
        let mut noise = handshake(dial, b"linkloom/udp/v1")?;
        let mut b = [0; 258];
        let result = (|| {
            for step in 0..3 {
                if (step % 2 == 0) == dial {
                    let n = noise.write_message(&[], &mut b[2..])?;
                    write_frame(&mut wr, &mut b, n)?;
                } else {
                    let n = read_frame(&mut rd, &mut b)?;
                    ensure!(noise.read_message(&b[..n], &mut [])? == 0, "意外握手数据");
                }
            }
            Ok(())
        })();
        if let Err(e) = result {
            close.close();
            return Err(e);
        }
        Self::established(noise, rd, wr, Arc::new(move || close.close()), true)
    }
    fn established(
        noise: snow::HandshakeState,
        mut rd: impl Read + Send + 'static,
        mut wr: impl Write + Send + 'static,
        close: Arc<dyn Fn() + Send + Sync>,
        encrypted: bool,
    ) -> Result<Self> {
        // Both people must compare the same transcript on their own screens.
        let hash = noise.get_handshake_hash();
        let code = format!(
            "{:02X}{:02X} {:02X}{:02X} {:02X}{:02X}",
            hash[0], hash[1], hash[2], hash[3], hash[4], hash[5]
        );
        let cipher = Arc::new(Mutex::new(noise.into_transport_mode()?));
        let enc = cipher.clone();
        let (tx, outgoing) = bounded(8);
        let (control, priority) = bounded(64);
        let (incoming, rx) = bounded(12);
        let close_writer = close.clone();
        let close_reader = close.clone();
        thread::spawn(move || {
            let mut run = || -> Result<()> {
                let mut b = Zeroizing::new(vec![0; 65537]);
                let mut plain = Zeroizing::new(vec![0; 65535]);
                loop {
                    // Keep control traffic responsive even with a saturated upload.
                    // Chunk and End always share the same ordered bulk queue.
                    let msg = crossbeam_channel::select_biased! {
                        recv(priority) -> m => m?,
                        recv(outgoing) -> m => m?,
                    };
                    if let Msg::Flush(done) = msg {
                        let _ = done.try_send(());
                        continue;
                    }
                    if matches!(&msg, Msg::Picture{stop: Some(s), ..} | Msg::FramePulse{stop: Some(s), ..}
                        if s.load(std::sync::atomic::Ordering::Acquire))
                    {
                        continue;
                    }
                    let direct = !encrypted && matches!(msg, Msg::Chunk(..));
                    if direct {
                        let n = encode(&msg, &mut b[2..])?;
                        write_frame(&mut wr, &mut b, n)?;
                    } else {
                        let size = encode(&msg, &mut plain)?;
                        b[2] = 1;
                        let result = enc
                            .lock()
                            .unwrap()
                            .write_message(&plain[..size], &mut b[3..]);
                        if has_pairing_secret(&msg) {
                            plain[..size].zeroize();
                        }
                        let n = result?;
                        write_frame(&mut wr, &mut b, n + 1)?;
                    }
                }
            };
            let _ = run();
            close_writer();
        });
        thread::spawn(move || {
            let mut run = || -> Result<()> {
                let mut b = Zeroizing::new(vec![0; 65535]);
                let mut plain = Zeroizing::new(vec![0; 65535]);
                loop {
                    let n = read_frame(&mut rd, &mut b)?;
                    let message = match b[0] {
                        0 if !encrypted => decode(&b[..n])?,
                        1 => {
                            let m = cipher.lock().unwrap().read_message(&b[1..n], &mut plain)?;
                            let message = decode(&plain[..m])?;
                            if has_pairing_secret(&message) {
                                plain[..m].zeroize();
                            }
                            message
                        }
                        _ => anyhow::bail!("无效传输模式"),
                    };
                    incoming.send(message).context("会话结束")?;
                }
            };
            let _ = run();
            close_reader();
        });
        Ok(Self {
            code,
            tx,
            rx,
            close,
            control,
        })
    }
    pub fn input_room(&self) -> usize {
        // Reserve half the control slots for cancellation, receipts and heartbeat.
        32usize.saturating_sub(self.control.len())
    }
    pub fn heartbeats(&self) -> Sender<Msg> {
        self.control.clone()
    }
    // No commit may drop the old socket before the local result is written.
    pub fn flush_control(&self) -> Result<()> {
        let (send, recv) = bounded(1);
        self.send(Msg::Flush(send))?;
        recv.recv_timeout(Duration::from_secs(3))
            .context("控制消息尚未发送")
    }
    pub fn send(&self, m: Msg) -> Result<()> {
        if matches!(m, Msg::Chunk(..) | Msg::End(..)) {
            return self
                .tx
                .send_timeout(m, Duration::from_secs(2))
                .context("连接已中断或对方没有响应");
        }
        if matches!(m, Msg::Ping) && self.control.is_full() {
            return Ok(());
        }
        self.control.try_send(m).context("控制通道已中断或拥塞")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalid_chunks() {
        for bad in [vec![], vec![0, 0, 1], vec![0; 5], vec![0; 61446]] {
            assert!(decode(&bad).is_err());
        }
    }
    #[test]
    fn reusable_encoder_keeps_exact_frame_payloads() -> Result<()> {
        let mut bytes = [0xff; 64];
        let n = encode(&Msg::Chunk(0x01020304, vec![7, 8]), &mut bytes)?;
        assert_eq!(&bytes[..n], &[0, 1, 2, 3, 4, 7, 8]);
        let n = encode(
            &Msg::Picture {
                stop: None,
                id: 3,
                first: true,
                last: true,
                x: 100,
                y: 257,
                data: vec![9],
            },
            &mut bytes,
        )?;
        assert_eq!(&bytes[..n], &[2, 3, 0, 0, 0, 3, 0, 100, 1, 1, 9]);
        let n = encode(&Msg::FramePulse { stop: None, id: 3, x: 100, y: 257 }, &mut bytes)?;
        assert_eq!(&bytes[..n], &[3, 0, 0, 0, 3, 0, 100, 1, 1]);
        assert!(matches!(decode(&bytes[..n])?, Msg::FramePulse { stop: None, id: 3, x: 100, y: 257 }));
        assert!(decode(&bytes[..n-1]).is_err());
        assert!(decode(&bytes[..n+1]).is_err());
        let msg = Msg::Text("hello 连屿".into());
        let n = encode(&msg, &mut bytes)?;
        assert_eq!(&bytes[..n], &serde_json::to_vec(&msg)?);
        assert!(encode(&msg, &mut bytes[..2]).is_err());
        Ok(())
    }
    #[test]
    fn duplex() {
        let listen = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listen.local_addr().unwrap();
        let server = thread::spawn(move || Wire::open(listen.accept().unwrap().0, false).unwrap());
        let a = Wire::open(TcpStream::connect(addr).unwrap(), true).unwrap();
        let b = server.join().unwrap();
        assert_eq!(a.code, b.code);
        a.send(Msg::Chunk(3, vec![9; 61440])).unwrap();
        b.send(Msg::Confirm).unwrap();
        assert!(matches!(a.rx.recv().unwrap(), Msg::Confirm));
        assert!(matches!(b.rx.recv().unwrap(),Msg::Chunk(3,bytes) if bytes==vec![9;61440]));
    }
}
