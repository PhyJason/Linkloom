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
fn announce(ifaces: &[Adapter], name: &str) -> Result<()> {
    let bytes = format!("{BEACON}{name}");
    let mut failed = false;
    for a in ifaces {
        if let Some(addr) = a.beacon {
            let send = || -> std::io::Result<()> {
                let udp = UdpSocket::bind((a.ip, 0))?;
                udp.set_broadcast(true)?;
                udp.set_ttl(1)?;
                udp.send_to(bytes.as_bytes(), (addr, PORT))?;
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
        let Some(name) = std::str::from_utf8(&b[..n])
            .ok()
            .and_then(|s| s.strip_prefix(BEACON))
            .filter(|s| valid_name(s))
        else {
            continue;
        };
        let mut m = app.lock().unwrap();
        let peer = Peer {
            name: name.into(),
            ip: ip.to_string(),
            route: src.nic.route.clone(),
            seen: Instant::now(),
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
        loop {
            let cfg = {
                let m = app.lock().unwrap();
                if m.stopped {
                    return;
                }
                m.config.clone()
            };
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
                        if let Err(e) = announce(&ifaces, &cfg.name) {
                            discovery_error = e.to_string();
                        }
                    }
                }
                let mut m = app.lock().unwrap();
                m.listen_error = listen_error;
                m.discovery_error = discovery_error;
                #[cfg(windows)]
                {
                    m.listening = (tcp.is_some(), udp.is_some());
                }
                m.nics = ifaces.iter().map(|a| a.nic.clone()).collect();
                m.peers
                    .retain(|p| p.seen.elapsed() < Duration::from_secs(11));
            }
            if let Some(socket) = &udp {
                discover(&app, socket, &ifaces);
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
}
