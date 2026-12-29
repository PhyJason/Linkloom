use crate::{
    model::*,
    session::{self, Target},
};
use anyhow::{ensure, Result};
use if_addrs::{IfAddr, IfOperStatus};
use std::{
    net::{IpAddr, Ipv4Addr, TcpListener, UdpSocket},
    thread,
    time::{Duration, Instant},
};

pub const PORT: u16 = 47830;
const BEACON: &str = "LINKLOOM/1 ";
const AUTO_BEACON: &str = "LINKLOOM/AUTO1 ";
const AUTO_TTL: Duration = Duration::from_secs(8);
const AUTO_DIAL_STAGGER: Duration = Duration::from_millis(2500);

fn parse_auto_beacon(msg: &str) -> Option<(bool, &str)> {
    let rest = msg.strip_prefix(AUTO_BEACON)?;
    let (flag, name) = rest.split_once(':')?;
    let encrypted = match flag {
        "0" => false,
        "1" => true,
        _ => return None,
    };
    valid_name(name).then_some((encrypted, name))
}

fn pick_auto_dial_target(m: &Model, now: Instant) -> Option<Ipv4Addr> {
    if !m.lan_auto_direct || !m.config.visible || m.stopped || m.mini || !m.link.phase.is_empty() {
        return None;
    }
    #[cfg(windows)]
    if m.net_busy {
        return None;
    }
    m.peers
        .iter()
        .filter_map(|p| {
            if !p.auto_direct
                || p.auto_encrypted != m.config.encrypted
                || !matches!(p.route.as_str(), "局域网" | "链路直连" | "USB4 / 雷电")
            {
                return None;
            }
            let seen = p.auto_seen?;
            if now.saturating_duration_since(seen) >= AUTO_TTL {
                return None;
            }
            let peer_ip: Ipv4Addr = p.ip.parse().ok()?;
            if !(peer_ip.is_private() || peer_ip.is_link_local()) {
                return None;
            }
            if m.lan_auto_cooldown
                .iter()
                .any(|(addr, exp)| *addr == peer_ip && *exp > now)
            {
                return None;
            }
            let ready = p.local_ip.is_some_and(|local| local > peer_ip)
                || p.first_auto
                    .is_some_and(|first| now.saturating_duration_since(first) >= AUTO_DIAL_STAGGER);
            ready.then_some(peer_ip)
        })
        .min()
}
pub fn internal(ip: Ipv4Addr) -> bool {
    ip.is_private()
        || ip.is_link_local()
        || ip.is_loopback()
        || u32::from(ip) >> 22 == u32::from(Ipv4Addr::new(100, 64, 0, 0)) >> 22
}
pub fn route(name: &str, ip: Ipv4Addr) -> &'static str {
    let n = name.to_lowercase();
    if n.contains("zerotier") {
        "ZeroTier"
    } else if n.contains("tailscale") {
        "Tailscale"
    } else if n.contains("thunderbolt") || n.contains("usb4") {
        "USB4 / 雷电"
    } else if [
        "vpn",
        "virtual",
        "vethernet",
        "wintun",
        "vmware",
        "wireguard",
        "tap-",
        "tun ",
    ]
    .iter()
    .any(|s| n.contains(s))
    {
        "虚拟网卡"
    } else if ip.is_link_local() {
        "链路直连"
    } else {
        "局域网"
    }
}
struct Adapter {
    nic: Nic,
    ip: Ipv4Addr,
    mask: u32,
    beacon: Option<Ipv4Addr>,
}
fn adapters() -> Vec<Adapter> {
    let mut list = vec![];
    for i in if_addrs::get_if_addrs().unwrap_or_default() {
        let IfAddr::V4(a) = i.addr else { continue };
        if i.oper_status != IfOperStatus::Up || a.ip.is_loopback() || !internal(a.ip) {
            continue;
        }
        let r = route(&i.name, a.ip);
        // Directed broadcasts only on LAN / cable networks, not known overlays.
        let mask = u32::MAX
            .checked_shl(32 - a.prefixlen.min(32) as u32)
            .unwrap_or(0);
        let beacon = if matches!(r, "局域网" | "链路直连" | "USB4 / 雷电")
            && (8..=30).contains(&a.prefixlen)
            && !i.is_p2p
        {
            Some(Ipv4Addr::from(u32::from(a.ip) | !mask))
        } else {
            None
        };
        let nic = Nic {
            name: i.name,
            ip: a.ip.to_string(),
            route: r.into(),
        };
        list.push(Adapter {
            nic,
            ip: a.ip,
            mask,
            beacon,
        });
    }
    list.sort_by_key(|a| match a.nic.route.as_str() {
        "局域网" => 0,
        "USB4 / 雷电" | "链路直连" => 1,
        "ZeroTier" | "Tailscale" => 2,
        _ => 3,
    });
    list
}

#[cfg(windows)]
pub(crate) fn wake_packet(mac: &str) -> Result<[u8; 102]> {
    const ERROR: &str = "请输入目标设备网卡的 48 位单播 MAC，例如 02:11:22:33:44:55";
    let mac = mac.trim().as_bytes();
    let mut bytes = [0; 6];
    let separator = if mac.len() == 17 { Some(mac[2]) } else { None };
    ensure!(mac.len() == 12 || matches!(separator, Some(b':' | b'-')), ERROR);
    let stride = if separator.is_some() { 3 } else { 2 };
    for (i, byte) in bytes.iter_mut().enumerate() {
        let at = i * stride;
        let pair = &mac[at..at + 2];
        ensure!(
            pair.iter().all(u8::is_ascii_hexdigit)
                && (i == 5 || separator.is_none() || Some(mac[at + 2]) == separator),
            ERROR
        );
        *byte = u8::from_str_radix(std::str::from_utf8(pair)?, 16)?;
    }
    ensure!(bytes != [0; 6] && bytes[0] & 1 == 0, ERROR);
    let mut packet = [255; 102];
    for block in packet[6..].as_chunks_mut::<6>().0 {
        *block = bytes;
    }
    Ok(packet)
}

#[cfg(windows)]
fn wake_route(ifaces: &[Adapter], target: Ipv4Addr) -> Result<(Ipv4Addr, Ipv4Addr)> {
    ensure!(
        internal(target) && !target.is_loopback() && !ifaces.iter().any(|a| a.ip == target),
        "只可唤醒同一局域网内的另一台设备"
    );
    let host = u32::from(target);
    let mut routes = ifaces.iter().filter_map(|adapter| {
        let broadcast = adapter.beacon?;
        let network = u32::from(adapter.ip) & adapter.mask;
        (host & adapter.mask == network).then_some((adapter, broadcast, network))
    });
    let route = routes.clone().max_by_key(|(adapter, _, _)| adapter.mask.count_ones());
    let (adapter, broadcast, network) = route.ok_or_else(|| {
        anyhow::anyhow!("目标不在可广播的本机网段；请连接到同一局域网，不走中继或虚拟网卡")
    })?;
    ensure!(host != network && target != broadcast, "不能使用网段或广播地址作为设备地址");
    ensure!(
        !routes.any(|(other, _, _)| other.mask == adapter.mask && other.ip != adapter.ip),
        "此地址匹配多个本机网卡，请只保留目标所在的同网段连接后再试"
    );
    Ok((adapter.ip, broadcast))
}

#[cfg(windows)]
pub(crate) fn wake(target: Ipv4Addr, packet: &[u8; 102]) -> Result<()> {
    let (local, broadcast) = wake_route(&adapters(), target)?;
    let udp = UdpSocket::bind((local, 0))?;
    udp.set_broadcast(true)?;
    udp.set_ttl(1)?;
    ensure!(udp.send_to(packet, (broadcast, 9))? == packet.len(), "唤醒包未完整发送");
    Ok(())
}

fn announce(ifaces: &[Adapter], name: &str, auto_encrypted: Option<bool>) -> Result<()> {
    let bytes = format!("{BEACON}{name}");
    let auto_bytes = auto_encrypted.map(|enc| format!("{AUTO_BEACON}{}:{name}", u8::from(enc)));
    let mut failed = false;
    for a in ifaces {
        if let Some(addr) = a.beacon {
            let send = || -> std::io::Result<()> {
                let udp = UdpSocket::bind((a.ip, 0))?;
                udp.set_broadcast(true)?;
                udp.set_ttl(1)?;
                udp.send_to(bytes.as_bytes(), (addr, PORT))?;
                if let Some(auto) = &auto_bytes {
                    udp.send_to(auto.as_bytes(), (addr, PORT))?;
                }
                Ok(())
            };
            failed |= send().is_err();
        }
    }
    ensure!(!failed, "部分网卡广播失败，可手动连接");
    Ok(())
}
fn discover(app: &Shared, udp: &UdpSocket, ifaces: &[Adapter]) {
    let mut b = [0; 256];
    for _ in 0..32 {
        let Ok((n, from)) = udp.recv_from(&mut b) else {
            break;
        };
        let IpAddr::V4(ip) = from.ip() else { continue };
        if !internal(ip) || ifaces.iter().any(|i| i.ip == ip) {
            continue;
        }
        let Some(src) = ifaces
            .iter()
            .find(|i| i.beacon.is_some() && (u32::from(i.ip) ^ u32::from(ip)) & i.mask == 0)
        else {
            continue;
        };
        let Ok(text) = std::str::from_utf8(&b[..n]) else {
            continue;
        };
        let parsed = if let Some((enc, name)) = parse_auto_beacon(text) {
            (name, Some(enc))
        } else if let Some(name) = text.strip_prefix(BEACON).filter(|s| valid_name(s)) {
            (name, None)
        } else {
            continue;
        };
        let now = Instant::now();
        let mut m = app.lock().unwrap();
        let ip_str = ip.to_string();
        let prev = m.peers.iter().find(|p| p.ip == ip_str);
        let (auto_direct, auto_encrypted, auto_seen, first_auto, local_ip) = match parsed.1 {
            Some(enc) => (
                true,
                enc,
                Some(now),
                prev.and_then(|p| p.first_auto).or(Some(now)),
                Some(src.ip),
            ),
            None => match prev.filter(|p| {
                p.auto_direct
                    && p.auto_seen
                        .is_some_and(|t| now.saturating_duration_since(t) < AUTO_TTL)
            }) {
                Some(p) => (
                    true,
                    p.auto_encrypted,
                    p.auto_seen,
                    p.first_auto,
                    p.local_ip,
                ),
                None => (false, false, None, None, None),
            },
        };
        let peer = Peer {
            name: parsed.0.into(),
            ip: ip_str,
            route: src.nic.route.clone(),
            auto_direct,
            auto_encrypted,
            auto_seen,
            first_auto,
            local_ip,
            seen: now,
        };
        if let Some(p) = m.peers.iter_mut().find(|p| p.ip == peer.ip) {
            *p = peer;
        } else if m.peers.len() < 32 {
            m.peers.push(peer);
        }
    }
}
pub fn start(app: Shared) {
    thread::spawn(move || {
        let mut ifaces = vec![];
        let mut tcp = None;
        let mut udp = None;
        let mut next = Instant::now();
        let mut last_epoch = 0u64;
        let mut mismatch_noted_epoch = u64::MAX;
        loop {
            let (cfg, auto_direct, idle, epoch) = {
                let m = app.lock().unwrap();
                if m.stopped {
                    return;
                }
                (
                    m.config.clone(),
                    m.lan_auto_direct,
                    m.link.phase.is_empty(),
                    m.lan_auto_epoch,
                )
            };
            if epoch != last_epoch {
                last_epoch = epoch;
                next = Instant::now();
            }
            if !cfg.visible {
                udp = None;
                tcp = None;
                app.lock().unwrap().peers.clear();
            }
            if Instant::now() >= next {
                next = Instant::now() + Duration::from_secs(3);
                ifaces = adapters();
                let mut listen_error = String::new();
                let mut discovery_error = String::new();
                if cfg.visible {
                    if tcp.is_none() {
                        tcp = TcpListener::bind(("0.0.0.0", PORT))
                            .and_then(|t| {
                                t.set_nonblocking(true)?;
                                Ok(t)
                            })
                            .ok();
                        if tcp.is_none() {
                            listen_error = format!("无法监听 TCP {PORT}，请确认没有重复打开连屿");
                        }
                    }
                    if udp.is_none() {
                        udp = UdpSocket::bind(("0.0.0.0", PORT))
                            .and_then(|s| {
                                s.set_nonblocking(true)?;
                                Ok(s)
                            })
                            .ok();
                    }
                    if udp.is_none() {
                        discovery_error = format!("UDP {PORT} 不可用，请手动连接");
                    }
                    if tcp.is_some() {
                        let auto_enc = (auto_direct && idle).then_some(cfg.encrypted);
                        if let Err(e) = announce(&ifaces, &cfg.name, auto_enc) {
                            discovery_error = e.to_string();
                        }
                    }
                }
                let now = Instant::now();
                let mut m = app.lock().unwrap();
                m.listen_error = listen_error;
                m.discovery_error = discovery_error;
                #[cfg(windows)]
                {
                    m.listening = (tcp.is_some(), udp.is_some());
                }
                m.nics = ifaces.iter().map(|a| a.nic.clone()).collect();
                for p in &mut m.peers {
                    if p.auto_direct
                        && !p
                            .auto_seen
                            .is_some_and(|t| now.saturating_duration_since(t) < AUTO_TTL)
                    {
                        p.auto_direct = false;
                        p.auto_seen = None;
                        p.first_auto = None;
                        p.local_ip = None;
                    }
                }
                m.peers
                    .retain(|p| now.saturating_duration_since(p.seen) < Duration::from_secs(11));
                m.lan_auto_cooldown.retain(|(_, exp)| *exp > now);
            }
            if let Some(socket) = &udp {
                discover(&app, socket, &ifaces);
            }
            let dial_target = {
                let now = Instant::now();
                let mut m = app.lock().unwrap();
                if let Some(ip) = pick_auto_dial_target(&m, now) {
                    m.note_lan_auto_cooldown(ip, Duration::from_secs(12));
                    Some(ip)
                } else {
                    if m.lan_auto_direct
                        && m.link.phase.is_empty()
                        && mismatch_noted_epoch != epoch
                        && m.peers.iter().any(|p| {
                            p.auto_direct
                                && p.auto_seen
                                    .is_some_and(|t| now.saturating_duration_since(t) < AUTO_TTL)
                                && p.auto_encrypted != m.config.encrypted
                        })
                    {
                        mismatch_noted_epoch = epoch;
                        m.note("发现同网直连试验设备，但两端「直连文件加密」设置不一致，请设成相同");
                    }
                    None
                }
            };
            if let Some(ip) = dial_target {
                let _ = session::connect(&app, Target::Direct(ip));
            }
            if let Some(listener) = &tcp {
                if let Ok((socket, addr)) = listener.accept() {
                    if matches!(addr.ip(),IpAddr::V4(v) if internal(v)) {
                        let _ = session::connect(&app, Target::Incoming(socket));
                    }
                }
            }
            thread::sleep(Duration::from_millis(110));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accepted_routes() {
        for addr in [
            "10.1.0.1",
            "172.23.10.1",
            "192.168.0.8",
            "100.127.255.254",
            "169.254.10.11",
        ] {
            assert!(internal(addr.parse().unwrap()));
        }
        for addr in ["100.128.0.1", "8.8.8.8", "0.0.0.0", "224.0.0.1"] {
            assert!(!internal(addr.parse().unwrap()));
        }
        assert_eq!(route("ZeroTier One [abc]", Ipv4Addr::LOCALHOST), "ZeroTier");
    }

    #[cfg(windows)]
    #[test]
    fn wake_packet_is_exact_and_only_accepts_unicast_mac() {
        let expected = [0x02, 0x11, 0x22, 0x33, 0x44, 0x55];
        for value in ["02:11:22:33:44:55", "02-11-22-33-44-55", "021122334455"] {
            let actual = wake_packet(value).unwrap();
            assert_eq!(&actual[..6], [0xff; 6]);
            let (copies, tail) = actual[6..].as_chunks::<6>();
            assert_eq!(copies.len(), 16);
            assert!(tail.is_empty() && copies.iter().all(|mac| *mac == expected));
        }
        for invalid in ["", "00:00:00:00:00:00", "ff:ff:ff:ff:ff:ff", "01:11:22:33:44:55",
            "02-11:22-33-44-55", "0:11:22:33:44:55", "02:１1:22:33:44:55", "02:11:22:33:44:gp"] {
            assert!(wake_packet(invalid).is_err(), "{invalid}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn wake_route_is_single_local_broadcast_never_an_overlay() {
        let ip = |s: &str| s.parse::<Ipv4Addr>().unwrap();
        let make = |local: &str, broadcast: Option<&str>, mask| Adapter {
            nic: Nic { name: String::new(), ip: local.into(), route: String::new() },
            ip: ip(local), mask, beacon: broadcast.map(ip),
        };
        let ifaces = [
            make("10.1.2.3", Some("10.255.255.255"), 0xff00_0000),
            make("10.4.5.6", Some("10.4.5.255"), 0xffff_ff00),
            make("192.168.1.2", Some("192.168.1.255"), 0xffff_ff00),
            make("100.100.30.1", None, 0xffff_ff00),
        ];
        assert_eq!(wake_route(&ifaces, ip("10.4.5.7")).unwrap(), (ip("10.4.5.6"), ip("10.4.5.255")));
        for denied in ["10.4.5.6", "10.4.5.0", "10.4.5.255", "192.168.1.0", "192.168.1.255", "192.168.2.6", "100.100.30.2", "1.1.1.1", "127.0.0.2"] {
            assert!(wake_route(&ifaces, ip(denied)).is_err(), "{denied}");
        }
        let ambiguous = [
            make("192.168.1.2", Some("192.168.1.255"), 0xffff_ff00),
            make("192.168.1.3", Some("192.168.1.255"), 0xffff_ff00),
        ];
        assert!(wake_route(&ambiguous, ip("192.168.1.5")).is_err());
    }

    #[test]
    fn auto_beacon_parsing_and_target_selection() {
        assert_eq!(parse_auto_beacon("LINKLOOM/AUTO1 1:WinPC"), Some((true, "WinPC")));
        assert_eq!(parse_auto_beacon("LINKLOOM/AUTO1 0:手机-ab12"), Some((false, "手机-ab12")));
        for bad in [
            "LINKLOOM/1 WinPC",
            "LINKLOOM/AUTO1 2:WinPC",
            "LINKLOOM/AUTO1 1:",
            "LINKLOOM/AUTO1 1:bad/name",
            "LINKLOOM/AUTO1 noflag",
        ] {
            assert_eq!(parse_auto_beacon(bad), None, "{bad}");
        }

        let app = Model::new(Config {
            name: "WinPC".into(),
            dir: std::path::PathBuf::new(),
            visible: true,
            encrypted: true,
            side: default_side(),
        });
        let now = Instant::now();
        let peer = |ip: &str, route: &str, enc: bool, local: &str, first: Instant| Peer {
            name: "Peer".into(),
            ip: ip.into(),
            route: route.into(),
            auto_direct: true,
            auto_encrypted: enc,
            auto_seen: Some(now),
            first_auto: Some(first),
            local_ip: Some(local.parse().unwrap()),
            seen: now,
        };
        let mut m = app.lock().unwrap();
        // Disabled -> None
        m.peers.push(peer("192.168.1.10", "局域网", true, "192.168.1.20", now));
        assert_eq!(pick_auto_dial_target(&m, now), None);

        // Enabled and local > peer -> immediate dial
        m.lan_auto_direct = true;
        assert_eq!(pick_auto_dial_target(&m, now), Some("192.168.1.10".parse().unwrap()));

        // Not visible -> None
        m.config.visible = false;
        assert_eq!(pick_auto_dial_target(&m, now), None);
        m.config.visible = true;

        // Encryption mismatch -> None
        m.peers[0].auto_encrypted = false;
        assert_eq!(pick_auto_dial_target(&m, now), None);
        m.peers[0].auto_encrypted = true;

        // Overlay route -> None
        m.peers[0].route = "ZeroTier".into();
        assert_eq!(pick_auto_dial_target(&m, now), None);
        m.peers[0].route = "局域网".into();

        // Cooldown -> None
        m.note_lan_auto_cooldown("192.168.1.10".parse().unwrap(), Duration::from_secs(10));
        assert_eq!(pick_auto_dial_target(&m, now), None);
        m.lan_auto_cooldown.clear();

        // local < peer waits for stagger
        m.peers[0].local_ip = Some("192.168.1.5".parse().unwrap());
        m.peers[0].first_auto = Some(now);
        assert_eq!(pick_auto_dial_target(&m, now), None);
        assert_eq!(
            pick_auto_dial_target(&m, now + AUTO_DIAL_STAGGER),
            Some("192.168.1.10".parse().unwrap())
        );

        // Expired auto_seen -> None
        m.peers[0].auto_seen = Some(now);
        assert_eq!(pick_auto_dial_target(&m, now + AUTO_TTL), None);

        // Deterministic minimum peer IP when multiple eligible
        m.peers[0].local_ip = Some("192.168.1.50".parse().unwrap());
        m.peers.push(peer("192.168.1.8", "局域网", true, "192.168.1.50", now));
        assert_eq!(pick_auto_dial_target(&m, now), Some("192.168.1.8".parse().unwrap()));
    }
}
