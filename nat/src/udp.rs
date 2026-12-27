//! Bounded and explicit IPv4 candidate gathering and port opening.
use anyhow::{bail, ensure, Context, Result};
use hmac::{Hmac, Mac};
use sha2::Sha256;
use std::{
    io::ErrorKind,
    net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

const TICK: Duration = Duration::from_millis(160);
const TIMEOUT: Duration = Duration::from_millis(40);
const COOKIE: [u8; 4] = [0x21, 0x12, 0xa4, 0x42];
const PROBE_MARKER: &[u8; 5] = b"LLUP1";
const PROBE_LEN: usize = 7 + 32;
// Receive the full IPv4 UDP payload so oversized untrusted traffic can be
// ignored rather than causing an early WSAEMSGSIZE failure on Windows.
const UDP_V4_MAX: usize = 65_507;
type HmacSha256 = Hmac<Sha256>;

#[derive(Clone, Copy, Debug)]
pub enum Scope {
    /// Only public unicast candidates. Does not alter any firewall setting.
    PublicV4,
    /// Only 127.0.0.1; intended for isolated tests, never a client default.
    LoopbackV4,
}

pub(crate) fn permitted(scope: Scope, ip: Ipv4Addr) -> bool {
    if matches!(scope, Scope::LoopbackV4) {
        return ip == Ipv4Addr::LOCALHOST;
    }
    let [a, b, c, _] = ip.octets();
    // No reflection toward internal/reserved networks or link-local services.
    !ip.is_private()
        && !ip.is_loopback()
        && !ip.is_link_local()
        && !ip.is_documentation()
        && !(a == 100 && (64..=127).contains(&b))
        && !(a == 198 && matches!(b, 18 | 19))
        && !(a == 192 && b == 0 && c == 0)
        && !(a == 192 && b == 88 && c == 99)
        && a != 0
        && a < 224
}

fn permitted_endpoint(scope: Scope, addr: SocketAddrV4) -> bool {
    addr.port() > 1023 && permitted(scope, *addr.ip())
}

/// Validate a configured public IPv4 endpoint without I/O.
pub fn valid_public_endpoint(addr: SocketAddrV4) -> bool {
    permitted_endpoint(Scope::PublicV4, addr)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Initiator,
    Responder,
}
impl Role {
    fn byte(self) -> u8 {
        (self == Self::Responder).into()
    }
}

pub(crate) fn configure(socket: &UdpSocket) -> Result<()> {
    socket.set_read_timeout(Some(TIMEOUT))?;
    socket.set_write_timeout(Some(TIMEOUT))?;
    Ok(())
}

fn can_retry(kind: ErrorKind) -> bool {
    // An unreachable notification (especially on Windows) can race the other
    // side opening its mapping. Retry only within the original small budget.
    matches!(
        kind,
        ErrorKind::WouldBlock
            | ErrorKind::TimedOut
            | ErrorKind::Interrupted
            | ErrorKind::ConnectionRefused
            | ErrorKind::ConnectionReset
    )
}

/// Obtain one server-reflexive address from an explicitly configured STUN server.
/// This is an advisory STUN result (not a trusted identity or a secure channel).
/// No fallback to any built-in or Internet-sourced STUN servers. Source address
/// and unpredictable transaction ID are both checked before accepting a reply.
pub fn observe(
    socket: &UdpSocket,
    server: SocketAddrV4,
    scope: Scope,
    cancel: &AtomicBool,
) -> Result<SocketAddrV4> {
    ensure!(permitted_endpoint(scope, server), "STUN 地址超出允许范围");
    configure(socket)?;
    let mut query = [0u8; 20];
    query[..2].copy_from_slice(&[0, 1]);
    query[4..8].copy_from_slice(&COOKIE);
    getrandom::fill(&mut query[8..]).map_err(|_| anyhow::anyhow!("系统随机源不可用"))?;
    let server = SocketAddr::V4(server);
    let mut buf = vec![0u8; UDP_V4_MAX];
    // No response-driven retransmissions or unbounded waiting.
    for _ in 0..3 {
        ensure!(!cancel.load(Ordering::Acquire), "已取消 UDP 候选检查");
        socket
            .send_to(&query, server)
            .context("无法访问已配置的 STUN 服务器")?;
        let deadline = Instant::now() + Duration::from_millis(320);
        while Instant::now() < deadline {
            ensure!(!cancel.load(Ordering::Acquire), "已取消 UDP 候选检查");
            match socket.recv_from(&mut buf) {
                Ok((n, src)) if src == server && n <= 1024 => {
                    if let Some(addr) = st_reply(&query[8..], &buf[..n]) {
                        ensure!(
                            permitted_endpoint(scope, addr),
                            "服务器返回不受支持的 IPv4 候选"
                        );
                        return Ok(addr);
                    }
                }
                Ok(_) => {}
                Err(e) if can_retry(e.kind()) => {}
                Err(_) => bail!("UDP 候选查询不可用"),
            }
        }
    }
    bail!("UDP 候选查询超时，继续使用中继")
}

fn st_reply(transaction: &[u8], packet: &[u8]) -> Option<SocketAddrV4> {
    let head = packet.get(..20)?;
    let len = u16::from_be_bytes(head[2..4].try_into().ok()?) as usize;
    if head[..2] != [1, 1]
        || head[4..8] != COOKIE
        || head[8..] != *transaction
        || len & 3 != 0
        || packet.len() != len + 20
    {
        return None;
    }
    let mut rest = &packet[20..];
    let mut observed = None;
    while !rest.is_empty() {
        let attribute = rest.get(..4)?;
        let size = u16::from_be_bytes(attribute[2..4].try_into().ok()?) as usize;
        let value = rest.get(4..4 + size)?;
        if attribute[..2] == [0, 0x20] {
            if value.len() != 8 || value[..2] != [0, 1] || observed.is_some() {
                return None;
            }
            let port = u16::from_be_bytes(value[2..4].try_into().ok()?) ^ 0x2112;
            let mut ip = [0; 4];
            for i in 0..4 {
                ip[i] = value[4 + i] ^ COOKIE[i];
            }
            observed = Some(SocketAddrV4::new(Ipv4Addr::from(ip), port));
        }
        rest = rest.get(4 + size.div_ceil(4) * 4..)?;
    }
    observed
}

fn auth(key: &[u8; 32], prefix: &[u8]) -> HmacSha256 {
    let mut mac = HmacSha256::new_from_slice(key).expect("valid HMAC key size");
    mac.update(b"linkloom/udp-path/v1");
    mac.update(prefix);
    mac
}
fn probe(key: &[u8; 32], role: Role, ack: bool) -> [u8; PROBE_LEN] {
    let mut packet = [0u8; PROBE_LEN];
    packet[..5].copy_from_slice(PROBE_MARKER);
    packet[5] = role.byte();
    packet[6] = u8::from(ack);
    let tag = auth(key, &packet[..7]).finalize().into_bytes();
    packet[7..].copy_from_slice(&tag);
    packet
}
fn authentic(packet: &[u8], key: &[u8; 32], role: Role) -> Option<bool> {
    if packet.len() != PROBE_LEN
        || &packet[..5] != PROBE_MARKER
        || packet[5] != 1 - role.byte()
        || packet[6] > 1
    {
        return None;
    }
    auth(key, &packet[..7]).verify_slice(&packet[7..]).ok()?;
    Some(packet[6] == 1)
}

/// Send fixed-size authenticated probes to exactly one allowed peer candidate.
/// Both callers must have approved the attempt over an independently verified
/// connection and supplied the same fresh 256-bit key. Valid responses never
/// trigger extra packets. There is no packet reflection, scanning, port range or
/// implicit permission to switch a session to UDP.
pub fn punch(
    socket: &UdpSocket,
    peer: SocketAddrV4,
    role: Role,
    key: &[u8; 32],
    scope: Scope,
    cancel: &AtomicBool,
) -> Result<()> {
    ensure!(permitted_endpoint(scope, peer), "UDP 对端地址超出允许范围");
    ensure!(key.iter().any(|b| *b != 0), "缺少专用 UDP 尝试密钥");
    configure(socket)?;
    let peer = SocketAddr::V4(peer);
    let hello = probe(key, role, false);
    let ack = probe(key, role, true);
    let mut seen = false;
    let mut acknowledged = false;
    let mut sent_ack = false;
    let mut buf = vec![0u8; UDP_V4_MAX];
    for _ in 0..16 {
        ensure!(!cancel.load(Ordering::Acquire), "已取消 UDP 路径检查");
        match socket.send_to(if seen { &ack } else { &hello }, peer) {
            Ok(_) => sent_ack |= seen,
            Err(e) if can_retry(e.kind()) => {}
            Err(e) => return Err(e).context("UDP 路径不可用"),
        }
        // Keep the fixed budget even if we already received an ack. The
        // peer may not have seen any of ours yet. In particular a slightly
        // delayed listener cannot otherwise recover from a couple of losses.
        // Do not emit an additional datagram in response to any packet.
        let deadline = Instant::now() + TICK;
        while Instant::now() < deadline {
            ensure!(!cancel.load(Ordering::Acquire), "已取消 UDP 路径检查");
            match socket.recv_from(&mut buf) {
                Ok((n, addr)) if addr == peer => {
                    if let Some(is_ack) = authentic(&buf[..n], key, role) {
                        seen = true;
                        acknowledged |= is_ack;
                    }
                }
                Ok(_) => {}
                Err(e) if can_retry(e.kind()) => {}
                Err(_) => bail!("UDP 路径不可用"),
            }
        }
    }
    ensure!(sent_ack && acknowledged, "UDP 直连检查未通过，继续使用中继");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    fn socket() -> (UdpSocket, SocketAddrV4) {
        let s = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let SocketAddr::V4(addr) = s.local_addr().unwrap() else {
            panic!()
        };
        (s, addr)
    }
    fn st_test_response(query: &[u8], addr: SocketAddrV4) -> Vec<u8> {
        let mut msg = vec![1, 1, 0, 12];
        msg.extend_from_slice(&query[4..20]);
        msg.extend([0, 0x20, 0, 8, 0, 1]);
        msg.extend((addr.port() ^ 0x2112).to_be_bytes());
        msg.extend(
            addr.ip()
                .octets()
                .iter()
                .zip(COOKIE)
                .map(|(ip, mask)| ip ^ mask),
        );
        msg
    }
    #[test]
    fn strict_address_policy() {
        for blocked in [
            "10.0.1.1",
            "100.64.0.1",
            "169.254.169.254",
            "192.0.2.1",
            "192.0.0.9",
            "198.19.0.5",
            "224.0.0.1",
            "127.1.2.3",
            "255.255.255.255",
            "0.0.0.0",
        ] {
            assert!(
                !permitted(Scope::PublicV4, blocked.parse().unwrap()),
                "{blocked}"
            );
        }
        assert!(permitted(Scope::PublicV4, Ipv4Addr::new(1, 2, 3, 4)));
        assert!(permitted(Scope::PublicV4, Ipv4Addr::new(101, 64, 0, 1)));
        assert!(!valid_public_endpoint("1.2.3.4:1023".parse().unwrap()));
        assert!(valid_public_endpoint("1.2.3.4:1024".parse().unwrap()));
    }
    #[test]
    fn only_expected_stun_response_is_accepted() {
        let (client, local) = socket();
        let (server, addr) = socket();
        let (stranger, _) = socket();
        let helper = thread::spawn(move || {
            configure(&server).unwrap();
            server
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut query = [0; 64];
            let (n, peer) = server.recv_from(&mut query).unwrap();
            assert_eq!(n, 20);
            let mut reply = st_test_response(&query, SocketAddrV4::new(*local.ip(), 47831));
            stranger.send_to(&reply, peer).unwrap();
            reply[8] ^= 1;
            server.send_to(&reply, peer).unwrap();
            reply[8] ^= 1;
            reply.push(1);
            server.send_to(&reply, peer).unwrap();
            server.send_to(&[0; 1400], peer).unwrap();
            reply = st_test_response(&query, local);
            server.send_to(&reply, peer).unwrap();
        });
        assert_eq!(
            observe(&client, addr, Scope::LoopbackV4, &AtomicBool::new(false)).unwrap(),
            local
        );
        helper.join().unwrap();
    }
    #[test]
    fn peers_exercise_same_socket_bidirectionally() {
        let (a, addr_a) = socket();
        let (b, addr_b) = socket();
        let key = [3; 32];
        let worker = thread::spawn(move || {
            punch(
                &a,
                addr_b,
                Role::Initiator,
                &key,
                Scope::LoopbackV4,
                &AtomicBool::new(false),
            )
        });
        punch(
            &b,
            addr_a,
            Role::Responder,
            &key,
            Scope::LoopbackV4,
            &AtomicBool::new(false),
        )
        .unwrap();
        worker.join().unwrap().unwrap();
    }
    #[test]
    fn early_ack_never_removes_later_retry_opportunities() {
        let (a, addr_a) = socket();
        let (b, addr_b) = socket();
        let key = [6; 32];
        let worker = thread::spawn(move || {
            punch(
                &a,
                addr_b,
                Role::Initiator,
                &key,
                Scope::LoopbackV4,
                &AtomicBool::new(false),
            )
        });
        b.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let mut packet = [0u8; PROBE_LEN];
        let (n, from) = b.recv_from(&mut packet).unwrap();
        assert_eq!(from, SocketAddr::V4(addr_a));
        assert_eq!(authentic(&packet[..n], &key, Role::Responder), Some(false));
        let ack = probe(&key, Role::Responder, true);
        b.send_to(&ack, addr_a).unwrap();
        // Model several losses after the first accepted ack. In particular
        // the other side must not stop after merely sending two responses.
        for _ in 0..5 {
            let (n, from) = b.recv_from(&mut packet).unwrap();
            assert_eq!(from, SocketAddr::V4(addr_a));
            assert!(authentic(&packet[..n], &key, Role::Responder).is_some());
        }
        worker.join().unwrap().unwrap();
    }
    #[test]
    fn unpaired_role_and_wrong_key_never_advance_probe_state() {
        let p = probe(&[7; 32], Role::Initiator, true);
        assert_eq!(authentic(&p, &[7; 32], Role::Responder), Some(true));
        assert_eq!(authentic(&p, &[7; 32], Role::Initiator), None);
        assert_eq!(authentic(&p, &[8; 32], Role::Responder), None);
        assert_eq!(
            authentic(&p[..PROBE_LEN - 1], &[7; 32], Role::Responder),
            None
        );
        let (a, _) = socket();
        let (b, addr_b) = socket();
        let cancel = AtomicBool::new(true);
        assert!(punch(
            &a,
            addr_b,
            Role::Initiator,
            &[7; 32],
            Scope::LoopbackV4,
            &cancel
        )
        .is_err());
        configure(&b).unwrap();
        assert!(b.recv_from(&mut [0; PROBE_LEN]).is_err());
    }
}
