//! Noise protects control, input, text, names and final file digests in BOTH modes.
//! Only bulk file chunks can use the explicitly negotiated direct clear channel.
use crate::{audio_queue, files::Item, input::InputEvent, video};
use anyhow::{ensure, Context, Result};
use crossbeam_channel::{bounded, Receiver, Sender, TryRecvError};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Write},
    net::{Ipv4Addr, Shutdown, SocketAddr, TcpStream},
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
    RequestAccess(String, bool, bool), // device name, mobile, path upgrade
    PasswordAccess(String, bool),
    RequestAccountAccess(String, bool, bool),
    CheckAccount,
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
    FrameRate(u32, crate::video::FrameRate),
    Bitrate(u32, crate::video::Bitrate),
    Resolution(u32, crate::video::Resolution),
    PictureMode(u32, crate::video::PictureMode),
    AudioWant(u32, bool),
    AudioStatus(u32, bool),
    ConfirmUdp,
    UdpOffer(Option<linkloom_nat::Offer>, Option<[u8; 32]>),
    UdpReady(bool),
    RtcOffer(Option<String>),
    RtcAnswer(Option<String>),
    RtcReady(bool),
    VideoRtcOffer {
        id: u32,
        gen: u32,
        profile: String,
        width: u16,
        height: u16,
        fps: u8,
        sdp: String,
    },
    VideoRtcAnswer {
        id: u32,
        gen: u32,
        sdp: Option<String>,
    },
    VideoRtcFallback {
        id: u32,
        gen: u32,
    },
    AuthPassword(String),
    AuthResult(bool),
    #[serde(skip)]
    Flush(Sender<()>),
    Clip(bool),
    Text(String),
    ClipboardFiles(u32, Vec<Item>),
    Return(u32),
    Confirm,
    Ping,
    LatencyProbe(u32),
    LatencyEcho(u32),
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
        id: u32,
        first: bool,
        last: bool,
        x: u16,
        y: u16,
        data: Vec<u8>,
    },
    // Ordered behind the most recent JPEG. No image bytes.
    #[serde(skip)]
    FramePulse {
        id: u32,
        x: u16,
        y: u16,
    },
    // Binary audio is carried by its own bounded wire lane, not JSON or files.
    #[cfg_attr(not(windows), allow(dead_code))]
    #[serde(skip)]
    AudioFrame(u32, Zeroizing<Vec<u8>>),
    Stop(u32),
    #[serde(skip)]
    Chunk(u32, Vec<u8>),
}

fn has_pairing_secret(msg: &Msg) -> bool {
    matches!(
        msg,
        Msg::Invite(..)
            | Msg::AuthPassword(..)
            | Msg::UdpOffer(..)
            | Msg::RtcOffer(..)
            | Msg::RtcAnswer(..)
            | Msg::VideoRtcOffer { .. }
            | Msg::VideoRtcAnswer { .. }
    )
}

fn encode(msg: &Msg, mut dst: &mut [u8]) -> Result<usize> {
    let size = dst.len();
    if let Msg::Chunk(id, bytes) = msg {
        dst.write_all(&[0])?;
        dst.write_all(&id.to_be_bytes())?;
        dst.write_all(bytes)?;
    } else {
        serde_json::to_writer(&mut dst, msg)?;
    }
    Ok(size - dst.len())
}
fn encode_video(part: video::Part<'_>, mut dst: &mut [u8]) -> Result<usize> {
    let size = dst.len();
    if let Some(image) = &part.image {
        ensure!((1..=60000).contains(&image.bytes.len()), "画面分块过大");
        dst.write_all(&[2, u8::from(image.first) | (u8::from(image.last) << 1)])?;
    } else {
        dst.write_all(&[3])?;
    }
    dst.write_all(&part.id.to_be_bytes())?;
    dst.write_all(&part.x.to_be_bytes())?;
    dst.write_all(&part.y.to_be_bytes())?;
    if let Some(image) = part.image {
        dst.write_all(image.bytes)?;
    }
    Ok(size - dst.len())
}
fn encode_audio(id: u32, data: &[u8], mut dst: &mut [u8]) -> Result<usize> {
    ensure!(id != 0 && data.len() == audio_queue::PACKET_BYTES, "音频分片无效");
    dst.write_all(&[4])?;
    dst.write_all(&id.to_be_bytes())?;
    dst.write_all(data)?;
    Ok(data.len() + 5)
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
            id: u32::from_be_bytes(b[1..5].try_into()?),
            x: u16::from_be_bytes(b[5..7].try_into()?),
            y: u16::from_be_bytes(b[7..9].try_into()?),
        })
    } else if b.first() == Some(&4) {
        ensure!(b.len() == 5 + audio_queue::PACKET_BYTES, "音频分片长度无效");
        let id = u32::from_be_bytes(b[1..5].try_into()?);
        ensure!(id != 0, "音频会话错误");
        Ok(Msg::AudioFrame(id, Zeroizing::new(b[5..].to_vec())))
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

const INPUT_WINDOW: usize = 32;

pub struct Wire {
    pub code: String,
    pub(crate) account_channel: String,
    pub tx: Sender<Msg>,
    pub rx: Receiver<Msg>,
    pub(crate) video: video::MediaTx,
    #[cfg_attr(not(windows), allow(dead_code))]
    pub(crate) audio: audio_queue::MediaTx,
    pub(crate) tcp_ipv4: Option<(Ipv4Addr, Ipv4Addr)>,
    control: Sender<Msg>,
    #[cfg(windows)]
    input_wake: Receiver<()>,
    close: Arc<dyn Fn() + Send + Sync>,
}

enum Work {
    Message(Msg),
    Video,
    Audio(audio_queue::Packet),
}

struct WriteQueues {
    control: Receiver<Msg>,
    bulk: Receiver<Msg>,
    video: video::MediaRx,
    file_turn: bool,
    audio_turn: bool,
    audio: audio_queue::MediaRx,
    #[cfg(windows)]
    input_wake: Sender<()>,
}

impl WriteQueues {
    fn take_control(&self, msg: Msg) -> Work {
        #[cfg(windows)]
        if self.control.len() < INPUT_WINDOW {
            let _ = self.input_wake.try_send(());
        }
        Work::Message(msg)
    }
    fn next(&mut self) -> Result<Work> {
        loop {
            match self.control.try_recv() {
                Ok(msg) => return Ok(self.take_control(msg)),
                Err(TryRecvError::Disconnected) => anyhow::bail!("控制通道已关闭"),
                Err(TryRecvError::Empty) => {}
            }
            // Audio has a small independent budget and gets at most one turn
            // between other media. Always check urgent control first.
            if self.audio_turn {
                if let Some(packet) = self.audio.next() {
                    self.audio_turn = false;
                    return Ok(Work::Audio(packet));
                }
            }
            // Files retain FIFO order. When both lanes are busy, send one
            // fragment from each before taking another turn; never delay Stop.
            if self.file_turn {
                if let Ok(msg) = self.bulk.try_recv() {
                    self.file_turn = false;
                    self.audio_turn = true;
                    return Ok(Work::Message(msg));
                }
            }
            if self.video.ready() {
                self.file_turn = true;
                self.audio_turn = true;
                return Ok(Work::Video);
            }
            if let Ok(msg) = self.bulk.try_recv() {
                self.file_turn = false;
                self.audio_turn = true;
                return Ok(Work::Message(msg));
            }
            if let Some(packet) = self.audio.next() {
                self.audio_turn = false;
                return Ok(Work::Audio(packet));
            }
            crossbeam_channel::select_biased! {
                recv(self.control) -> m => return Ok(self.take_control(m?)),
                recv(self.bulk) -> m => {
                    self.file_turn = false;
                    self.audio_turn = true;
                    return Ok(Work::Message(m?));
                }
                recv(self.video.wake) -> wake => { wake?; }
                recv(self.audio.wake) -> wake => { wake?; }
            }
        }
    }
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
        let endpoints = match (socket.local_addr(), socket.peer_addr()) {
            (Ok(SocketAddr::V4(local)), Ok(SocketAddr::V4(peer))) => Some((*local.ip(), *peer.ip())),
            _ => None,
        };
        let rd = socket.try_clone()?;
        let wr = socket.try_clone()?;
        let mut wire = Self::established(
            noise,
            rd,
            wr,
            Arc::new(move || {
                let _ = socket.shutdown(Shutdown::Both);
            }),
            encrypted,
        )?;
        wire.tcp_ipv4 = endpoints;
        Ok(wire)
    }
    pub fn udp(path: linkloom_nat::Path, dial: bool) -> Result<Self> {
        let (rd, wr, close) = path.split();
        Self::upgrade(rd, wr, Arc::new(move || close.close()), dial, b"linkloom/udp/v1")
    }
    pub fn rtc(path: linkloom_rtc::Path, dial: bool) -> Result<Self> {
        let (rd, wr, close) = path.split();
        Self::upgrade(rd, wr, Arc::new(move || close.close()), dial, b"linkloom/rtc/v1")
    }
    fn upgrade(
        mut rd: impl Read + Send + 'static,
        mut wr: impl Write + Send + 'static,
        close: Arc<dyn Fn() + Send + Sync>,
        dial: bool,
        prologue: &[u8],
    ) -> Result<Self> {
        let mut b = [0; 258];
        let result = (|| -> Result<_> {
            let mut noise = handshake(dial, prologue)?;
            for step in 0..3 {
                if (step % 2 == 0) == dial {
                    let n = noise.write_message(&[], &mut b[2..])?;
                    write_frame(&mut wr, &mut b, n)?;
                } else {
                    let n = read_frame(&mut rd, &mut b)?;
                    ensure!(noise.read_message(&b[..n], &mut [])? == 0, "意外握手数据");
                }
            }
            Ok(noise)
        })();
        match result {
            Ok(noise) => Self::established(noise, rd, wr, close, true),
            Err(e) => {
                close();
                Err(e)
            }
        }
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
        let mut binding = Sha256::new();
        binding.update(b"AISlope v1 same-account channel binding\0");
        binding.update(hash);
        let account_channel = format!("{:x}", binding.finalize());
        let cipher = Arc::new(Mutex::new(noise.into_transport_mode()?));
        let enc = cipher.clone();
        let (tx, outgoing) = bounded(8);
        let (control, priority) = bounded(64);
        #[cfg(windows)]
        let (input_credit, input_wake) = bounded(1);
        let (incoming, rx) = bounded(12);
        let (video, media) = video::mailbox();
        let (audio, audio_packets) = audio_queue::mailbox();
        let close_writer = close.clone();
        let close_reader = close.clone();
        thread::spawn(move || {
            let run = || -> Result<()> {
                let mut b = Zeroizing::new(vec![0; 65537]);
                let mut plain = Zeroizing::new(vec![0; 65535]);
                let mut queues = WriteQueues {
                    control: priority,
                    bulk: outgoing,
                    video: media,
                    file_turn: false,
                    audio_turn: true,
                    audio: audio_packets,
                    #[cfg(windows)]
                    input_wake: input_credit,
                };
                loop {
                    let (size, secret, media) = match queues.next()? {
                        Work::Message(Msg::Flush(done)) => {
                            let _ = done.try_send(());
                            continue;
                        }
                        Work::Message(msg @ Msg::Chunk(..)) if !encrypted => {
                            let n = encode(&msg, &mut b[2..])?;
                            write_frame(&mut wr, &mut b, n)?;
                            continue;
                        }
                        Work::Message(msg) => (
                            encode(&msg, &mut plain)?,
                            has_pairing_secret(&msg),
                            false,
                        ),
                        Work::Audio(packet) => {
                            if !packet.stream.active() {
                                continue;
                            }
                            (encode_audio(packet.id, &packet.data, &mut plain)?, true, false)
                        }
                        Work::Video => {
                            let Some(part) = queues.video.part() else { continue };
                            (encode_video(part, &mut plain)?, false, true)
                        }
                    };
                    b[2] = 1;
                    let result = enc
                        .lock()
                        .unwrap()
                        .write_message(&plain[..size], &mut b[3..]);
                    if secret {
                        plain[..size].zeroize();
                    }
                    write_frame(&mut wr, &mut b, result? + 1)?;
                    if media {
                        queues.video.written();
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
                            if has_pairing_secret(&message) || matches!(message, Msg::AudioFrame(..)) {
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
            account_channel,
            tx,
            rx,
            video,
            audio,
            tcp_ipv4: None,
            close,
            control,
            #[cfg(windows)]
            input_wake,
        })
    }
    pub fn input_room(&self) -> usize {
        // Reserve half the control slots for cancellation, receipts and heartbeat.
        INPUT_WINDOW.saturating_sub(self.control.len())
    }
    #[cfg(windows)]
    pub(crate) fn input_credit(&self) -> Receiver<()> { self.input_wake.clone() }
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
        ensure!(!matches!(m, Msg::AudioFrame(..)), "音频必须使用受限通道");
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
    #[cfg(windows)]
    #[test]
    fn released_control_slot_wakes_input_immediately() -> Result<()> {
        let (tx,control)=bounded(64);
        let (_bulk_tx,bulk)=bounded(8);
        let (_video_tx,video)=video::mailbox();
        let (input_wake,notice)=bounded(1);
        let (_audio_tx,audio)=audio_queue::mailbox();
        let mut queues=WriteQueues{control,bulk,video,file_turn:false,audio_turn:true,audio,input_wake};
        for _ in 0..INPUT_WINDOW { tx.try_send(Msg::Ping)?; }
        assert!(notice.is_empty());
        assert!(matches!(queues.next()?,Work::Message(Msg::Ping)));
        notice.try_recv()?;
        assert_eq!(queues.control.len(),INPUT_WINDOW-1);
        Ok(())
    }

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
        let (tx, mut media) = video::mailbox();
        let stream = Arc::default();
        tx.frame(&stream, 3, video::Frame::jpeg(vec![9], 100, 257))?;
        assert!(media.ready());
        let n = encode_video(media.part().unwrap(), &mut bytes)?;
        assert_eq!(&bytes[..n], &[2, 3, 0, 0, 0, 3, 0, 100, 1, 1, 9]);
        media.written();
        tx.pulse(&stream, 3, 100, 257)?;
        assert!(media.ready());
        let n = encode_video(media.part().unwrap(), &mut bytes)?;
        assert_eq!(&bytes[..n], &[3, 0, 0, 0, 3, 0, 100, 1, 1]);
        assert!(matches!(decode(&bytes[..n])?, Msg::FramePulse { id: 3, x: 100, y: 257 }));
        assert!(decode(&bytes[..n-1]).is_err());
        assert!(decode(&bytes[..n+1]).is_err());
        let msg = Msg::Text("hello 连屿".into());
        let n = encode(&msg, &mut bytes)?;
        assert_eq!(&bytes[..n], &serde_json::to_vec(&msg)?);
        assert!(encode(&msg, &mut bytes[..2]).is_err());
        Ok(())
    }
    #[test]
    fn stop_preempts_media_and_file_tail_stays_fifo() -> Result<()> {
        let (urgent, control) = bounded(8);
        let (file, bulk) = bounded(8);
        let (screen, video) = video::mailbox();
        let stream = Arc::default();
        let (sound, audio) = audio_queue::mailbox();
        let audio_stream = Arc::<audio_queue::Stream>::default();
        audio_stream.enable();
        let mut queues = WriteQueues { control, bulk, video, file_turn: false, audio_turn: true, audio,
            #[cfg(windows)]
            input_wake: bounded(1).0,
        };
        screen.frame(&stream, 1, video::Frame::jpeg(vec![5; 80_000], 0, 0))?;
        file.send(Msg::Chunk(2, vec![10]))?;
        file.send(Msg::Chunk(2, vec![20]))?;
        file.send(Msg::End(2, [30; 32]))?;

        assert!(sound.offer(&audio_stream, 1, vec![55; audio_queue::PACKET_BYTES]));
        assert!(matches!(queues.next()?, Work::Audio(packet) if packet.data[0] == 55));
        assert!(matches!(queues.next()?, Work::Video));
        queues.video.written();
        assert!(sound.offer(&audio_stream, 1, vec![56; audio_queue::PACKET_BYTES]));
        urgent.send(Msg::Stop(9))?;
        assert!(matches!(queues.next()?, Work::Message(Msg::Stop(9))));
        assert!(matches!(queues.next()?, Work::Audio(packet) if packet.data[0] == 56));
        for byte in [10, 20] {
            assert!(matches!(queues.next()?, Work::Message(Msg::Chunk(2, data)) if data == [byte]));
            assert!(matches!(queues.next()?, Work::Video));
            queues.video.written();
        }
        assert!(matches!(queues.next()?, Work::Message(Msg::End(2, hash)) if hash == [30; 32]));
        assert!(matches!(queues.next()?, Work::Video));
        queues.video.written();
        assert!(stream.last_written().is_some());
        Ok(())
    }
    #[test]
    fn audio_binary_validates_lengths_and_travels_the_media_lane() -> Result<()> {
        let mut bytes = vec![0; audio_queue::PACKET_BYTES + 6];
        let packet = vec![0x27; audio_queue::PACKET_BYTES];
        let n = encode_audio(3, &packet, &mut bytes)?;
        assert!(decode(&bytes[..n-1]).is_err());
        assert!(decode(&bytes).is_err());
        assert!(encode_audio(0, &packet, &mut bytes).is_err());
        assert!(matches!(decode(&bytes[..n])?, Msg::AudioFrame(3, data) if *data == packet));
        let listen = std::net::TcpListener::bind("127.0.0.1:0")?;
        let addr = listen.local_addr()?;
        let server = thread::spawn(move || Wire::connect(listen.accept()?.0, false, true));
        let a = Wire::connect(TcpStream::connect(addr)?, true, true)?;
        let b = server.join().unwrap()?;
        let stream = Arc::<audio_queue::Stream>::default();
        assert!(!a.audio.offer(&stream, 3, packet.clone()));
        assert!(a.send(Msg::AudioFrame(3, Zeroizing::new(packet.clone()))).is_err());
        stream.enable();
        a.send(Msg::AudioStatus(3, true))?;
        assert!(a.audio.offer(&stream, 3, packet.clone()));
        assert!(matches!(b.rx.recv_timeout(Duration::from_secs(2))?, Msg::AudioStatus(3, true)));
        assert!(matches!(b.rx.recv_timeout(Duration::from_secs(2))?, Msg::AudioFrame(3, data) if *data == packet));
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
