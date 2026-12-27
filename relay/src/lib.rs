//! Room-scoped TCP rendezvous for Linkloom. The application must still authenticate
//! the other user and encrypt all data over the returned transport.
use anyhow::{bail, ensure, Context, Result};
use hmac::{Hmac, Mac};
use sha2::Sha256;
use std::{
    io::{ErrorKind, Read, Write},
    net::{TcpStream, ToSocketAddrs},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

mod server;
pub use server::{serve, serve_with_limit, DEFAULT_ROOMS, MAX_ROOMS};

const MAGIC: &[u8; 4] = b"LLR1";
const ID_MAGIC: &[u8; 4] = b"LLR2";
const AUTH: Duration = Duration::from_secs(6);
const WAIT: Duration = Duration::from_secs(120);
const READY: u8 = 1;
const BUSY: u8 = 2;
const EXPIRED: u8 = 3;
const FULL: u8 = 4;
type Key = [u8; 16];
// LLR1: magic || initiator flag || 32 bytes of randomness.
// LLR2: magic || initiator flag || u32 BE numeric ID || 28 bytes of randomness.
// Both server and client proofs authenticate the complete hello.
type Hello = [u8; 37];
type Room = Option<u32>; // None is reserved for the one legacy pair.

fn random(buf: &mut [u8]) -> Result<()> {
    getrandom::fill(buf).map_err(|e| anyhow::anyhow!("系统随机源不可用：{e}"))
}

pub fn generate_secret() -> Result<String> {
    let mut key = Key::default();
    random(&mut key)?;
    Ok(format!("{:032x}", u128::from_be_bytes(key)))
}

fn parse_key(secret: &str) -> Result<Key> {
    let key = secret.trim();
    ensure!(
        key.len() == 32 && key.bytes().all(|b| b.is_ascii_hexdigit()),
        "中继密钥应为 32 位十六进制字符串，请在服务器上运行 linkloom-relay keygen"
    );
    Ok(u128::from_str_radix(key, 16)?.to_be_bytes())
}

// Both proofs bind both random nonces and the requested role; use distinct labels
// to prevent reflecting a server proof back as a client proof.
fn proof(key: &Key, label: &[u8], hello: &Hello, nonce: &[u8]) -> Hmac<Sha256> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("HMAC accepts a 16-byte key");
    mac.update(label);
    mac.update(hello);
    mac.update(nonce);
    mac
}

fn check(cancel: &AtomicBool) -> Result<()> {
    ensure!(!cancel.load(Ordering::Relaxed), "已取消中继连接");
    Ok(())
}

// A total deadline, not just a per-read timeout: a slow peer cannot keep a slot
// forever by sending one byte every few seconds.
fn receive(
    mut socket: &TcpStream,
    mut bytes: &mut [u8],
    deadline: Instant,
    cancel: &AtomicBool,
) -> Result<()> {
    while !bytes.is_empty() {
        check(cancel)?;
        ensure!(Instant::now() < deadline, "中继响应超时");
        match socket.read(bytes) {
            Ok(0) => bail!("中继已断开连接"),
            Ok(n) => bytes = &mut bytes[n..],
            Err(e)
                if matches!(
                    e.kind(),
                    ErrorKind::TimedOut | ErrorKind::WouldBlock | ErrorKind::Interrupted
                ) => {}
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

fn prepare(socket: &TcpStream) -> Result<()> {
    socket.set_nonblocking(false)?;
    socket.set_read_timeout(Some(Duration::from_millis(200)))?;
    socket.set_write_timeout(Some(Duration::from_secs(3)))?;
    socket.set_nodelay(true)?;
    Ok(())
}

/// Connect to a private relay; exactly one initiator and one responder are required.
/// Returns a blocking stream with no read/write timeouts. Before sending any data,
/// perform the same end-to-end handshake and user verification as for a LAN peer.
pub fn rendezvous(
    server: &str,
    secret: &str,
    initiator: bool,
    cancel: &AtomicBool,
) -> Result<TcpStream> {
    connect(server, secret, initiator, cancel, None)
}

/// Like rendezvous, but pair within one nine-digit room on a v0.2+ relay.
/// The ID is a public routing label, not proof of the other party's identity.
pub fn rendezvous_id(
    server: &str,
    secret: &str,
    initiator: bool,
    cancel: &AtomicBool,
    id: &str,
) -> Result<TcpStream> {
    ensure!(
        id.len() == 9 && id.bytes().all(|b| b.is_ascii_digit()),
        "设备 ID 应为 9 位数字"
    );
    connect(server, secret, initiator, cancel, Some(id.parse()?))
}

fn connect(
    server: &str,
    secret: &str,
    initiator: bool,
    cancel: &AtomicBool,
    room: Room,
) -> Result<TcpStream> {
    check(cancel)?;
    let key = parse_key(secret)?;
    let addresses = server
        .trim()
        .to_socket_addrs()
        .context("请输入中继地址，例如 host:47831")?;
    let mut connected = None;
    for address in addresses.take(4) {
        check(cancel)?;
        if let Ok(socket) = TcpStream::connect_timeout(&address, Duration::from_secs(3)) {
            connected = Some(socket);
            break;
        }
    }
    check(cancel)?;
    let mut socket = connected.context("无法连接中继，请检查地址、端口和网络")?;
    prepare(&socket)?;

    let mut hello = [0; 37];
    hello[4] = u8::from(initiator);
    if let Some(id) = room {
        hello[..4].copy_from_slice(ID_MAGIC);
        hello[5..9].copy_from_slice(&id.to_be_bytes());
        random(&mut hello[9..])?;
    } else {
        hello[..4].copy_from_slice(MAGIC);
        random(&mut hello[5..])?;
    }
    socket.write_all(&hello)?;
    let mut reply = [0; 64];
    let received = receive(&socket, &mut reply, Instant::now() + AUTH, cancel);
    if room.is_some() {
        check(cancel)?;
        received.context("中继握手失败，请确认中继支持 ID 模式（需 0.2.0 或更高版本）")?;
    } else {
        received?;
    }
    let (nonce, server_mac) = reply.split_at(32);
    proof(&key, b"server", &hello, nonce)
        .verify_slice(server_mac)
        .map_err(|_| anyhow::anyhow!("中继身份验证失败，请核对服务器与密钥"))?;
    socket.write_all(
        &proof(&key, b"client", &hello, nonce)
            .finalize()
            .into_bytes(),
    )?;

    let mut status = [0];
    receive(&socket, &mut status, Instant::now() + WAIT + AUTH, cancel)?;
    match status[0] {
        READY => {
            check(cancel)?;
            socket.set_read_timeout(None)?;
            socket.set_write_timeout(None)?;
            Ok(socket)
        }
        BUSY => bail!("中继已有连接或两端角色相同，请一端等待、另一端发起"),
        EXPIRED => bail!("等候另一台设备超时，请重试"),
        FULL => bail!("中继房间已满，请稍后重试"),
        _ => bail!("无法识别中继响应"),
    }
}
