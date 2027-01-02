use crate::{
    model::*,
    session::{self, Target},
};
use anyhow::{ensure, Result};
use if_addrs::{IfAddr, IfOperStatus};
use std::{
    net::{IpAddr, Ipv4Addr, UdpSocket},
    thread,
    time::{Duration, Instant},
};

pub const PORT: u16 = 47830;
const BEACON: &str = "LINKLOOM/1 ";

pub fn is_cgnat(ip: Ipv4Addr) -> bool {
    u32::from(ip) >> 22 == u32::from(Ipv4Addr::new(100, 64, 0, 0)) >> 22
}
fn is_cellular(name_lower: &str) -> bool {
    ["rmnet", "ccmni", "clat", "pdp", "wwan", "cellular"]
        .iter()
        .any(|s| name_lower.contains(s))
}
pub fn internal(ip: Ipv4Addr) -> bool {
    ip.is_private() || ip.is_link_local() || ip.is_loopback() || is_cgnat(ip)
}
pub fn parse_direct_ip(raw: &str) -> Result<Ipv4Addr> {
    let trimmed = raw.trim();
    if let Some((host, port)) = trimmed.rsplit_once(':') {
        ensure!(port == PORT.to_string(), "直连端口固定为 {PORT}");
        return host.parse().map_err(|_| anyhow::anyhow!("请输入有效的 IPv4 地址"));
    }
    trimmed.parse().map_err(|_| anyhow::anyhow!("请输入有效的 IPv4 地址"))
}
pub fn route(name: &str, ip: Ipv4Addr) -> &'static str {
    let n = name.to_lowercase();
    if n.contains("zerotier") || n.starts_with("zt") {
        "ZeroTier"
    } else if n.contains("tailscale") || (is_cgnat(ip) && !is_cellular(&n)) {
        "Tailscale"
    } else if n.contains("thunderbolt") || n.contains("usb4") {
        "USB4 / 雷电"
    } else if n == "tun"
        || n.starts_with("tun")
        || n.starts_with("utun")
        || n.starts_with("tap")
        || [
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
        if i.oper_status != IfOperStatus::Up
            || a.ip.is_loopback()
            || !internal(a.ip)
            || is_cellular(&i.name.to_lowercase())
        {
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
        "Tailscale" => 0,
        "ZeroTier" => 1,
        "局域网" => 2,
        "USB4 / 雷电" | "链路直连" => 3,
        _ => 4,
    });
    list
}

pub(crate) fn on_local_subnet(local: Ipv4Addr, peer: Ipv4Addr) -> bool {
    (peer.is_private() || peer.is_link_local()) && adapters().iter().any(|a| {
        a.beacon.is_some() && a.ip == local && u32::from(local) & a.mask == u32::from(peer) & a.mask
    })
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

fn announce(ifaces: &[Adapter], name: &str) -> Result<()> {
    let bytes = format!("{BEACON}{name}");
    let mut failed = false;
    for a in ifaces {
        if let Some(addr) = a.beacon {
            let send = || -> std::io::Result<()> {
                let udp = UdpSocket::bind((a.ip, 0))?;
                udp.set_broadcast(true)?;
                udp.set_ttl(1)?;
                let directed = udp.send_to(bytes.as_bytes(), (addr, PORT));
                let local = udp.send_to(bytes.as_bytes(), (Ipv4Addr::BROADCAST, PORT));
                directed.or(local)?;
                Ok(())
            };
            failed |= send().is_err();
        }
    }
    ensure!(!failed, "部分网卡广播失败，可手动连接");
    Ok(())
}
fn discover(app: &Shared, udp: &mio::net::UdpSocket, ifaces: &[Adapter]) -> bool {
    let mut b = [0; 256];
    for _ in 0..32 {
        let Ok((n, from)) = udp.recv_from(&mut b) else {
            return false;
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
        let Some(name) = text.strip_prefix(BEACON).filter(|s| valid_name(s)) else {
            continue;
        };
        let now = Instant::now();
        let mut m = app.lock().unwrap();
        let peer = Peer {
            name: name.into(),
            ip: ip.to_string(),
            route: src.nic.route.clone(),
            seen: now,
        };
        if let Some(p) = m.peers.iter_mut().find(|p| p.ip == peer.ip) {
            *p = peer;
        } else if m.peers.len() < 32 {
            m.peers.push(peer);
        }
    }
    true // budget reached; continue draining on the next pass
}
pub fn start(app: Shared) {
    start_listener(app, (Ipv4Addr::UNSPECIFIED, PORT), true);
}

#[cfg(all(test, windows))]
pub(crate) fn start_local_test(app: Shared) {
    start_listener(app, (Ipv4Addr::LOCALHOST, 0), false);
}

fn start_listener(app: Shared, bind: (Ipv4Addr, u16), broadcast: bool) {
    thread::spawn(move || {
        let mut poll = match mio::Poll::new() {
            Ok(poll) => poll,
            Err(_) => {
                app.lock().unwrap().listen_error = "无法启动局域网监听".into();
                return;
            }
        };
        const TCP: mio::Token = mio::Token(0);
        const UDP: mio::Token = mio::Token(1);
        let mut events = mio::Events::with_capacity(8);
        let mut ifaces = vec![];
        let mut tcp = None;
        let mut udp = None;
        let mut next = Instant::now();
        let mut epoch = 0;
        let mut was_visible = false;
        loop {
            let (cfg, current_epoch) = {
                let m = app.lock().unwrap();
                if m.stopped {
                    return;
                }
                (m.config.clone(), m.network_epoch)
            };
            if current_epoch != epoch {
                // Refresh adapters, announce immediately, and retry only missing
                // listeners. Closing healthy sockets needlessly drops discovery.
                epoch = current_epoch;
                next = Instant::now();
            }
            if cfg.visible && !was_visible { next = Instant::now(); }
            was_visible = cfg.visible;
            if !cfg.visible {
                if let Some(ref mut s) = udp { let _ = poll.registry().deregister(s); }
                if let Some(ref mut s) = tcp { let _ = poll.registry().deregister(s); }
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
                        tcp = mio::net::TcpListener::bind(bind.into()).and_then(|mut socket| {
                            poll.registry().register(&mut socket, TCP, mio::Interest::READABLE)?;
                            Ok(socket)
                        }).ok();
                        if tcp.is_none() {
                            listen_error = format!("无法监听 TCP {PORT}，请确认没有重复打开连屿");
                        }
                    }
                    if udp.is_none() {
                        udp = mio::net::UdpSocket::bind(bind.into())
                            .and_then(|mut socket| {
                                poll.registry().register(&mut socket, UDP, mio::Interest::READABLE)?;
                                Ok(socket)
                            }).ok();
                    }
                    if udp.is_none() {
                        discovery_error = format!("UDP {PORT} 不可用，请手动连接");
                    }
                    if broadcast && tcp.is_some() {
                        if let Err(e) = announce(&ifaces, &cfg.name) {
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
                    m.network_applied = epoch;
                }
                m.nics = ifaces.iter().map(|a| a.nic.clone()).collect();
                m.peers
                    .retain(|p| now.saturating_duration_since(p.seen) < Duration::from_secs(11));
            }
            let mut saturated = false;
            if let Some(socket) = &udp { saturated |= discover(&app, socket, &ifaces); }
            if let Some(listener) = &tcp {
                let mut count = 0;
                while count < 16 {
                    let Ok((socket, addr)) = listener.accept() else { break; };
                    count += 1;
                    if matches!(addr.ip(), IpAddr::V4(v) if internal(v)) {
                        let _ = session::connect(&app, Target::Incoming(socket.into()));
                    }
                }
                saturated |= count == 16;
            }
            let delay = if saturated {
                // Avoid starvation under a burst while still draining edge-triggered sockets.
                Duration::from_millis(1)
            } else {
                next.saturating_duration_since(Instant::now()).min(Duration::from_millis(100))
            };
            if saturated {
                thread::sleep(delay);
            } else {
                let _ = poll.poll(&mut events, Some(delay));
            }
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
    fn route_classification_and_direct_ip_parsing() {
        let ip = |s: &str| s.parse::<Ipv4Addr>().unwrap();
        assert_eq!(route("Tailscale", ip("100.103.157.81")), "Tailscale");
        assert_eq!(route("tun0", ip("100.103.157.81")), "Tailscale");
        assert_eq!(route("utun3", ip("100.64.0.2")), "Tailscale");
        assert_eq!(route("ZeroTier One [159924d630beea16]", ip("192.168.192.66")), "ZeroTier");
        assert_eq!(route("zt0", ip("10.147.17.1")), "ZeroTier");
        assert_eq!(route("tun0", ip("192.168.192.66")), "虚拟网卡");
        assert_eq!(route("WLAN", ip("192.168.43.212")), "局域网");
        assert!(is_cellular("rmnet_data0"));
        assert_ne!(route("rmnet_data0", ip("100.64.12.3")), "Tailscale");
        assert_eq!(parse_direct_ip("100.103.157.81").unwrap(), ip("100.103.157.81"));
        assert_eq!(parse_direct_ip(" 192.168.192.66:47830 ").unwrap(), ip("192.168.192.66"));
        assert!(parse_direct_ip("100.103.157.81:1234").is_err());
        assert!(parse_direct_ip("not-an-ip").is_err());
    }
}
