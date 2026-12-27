//! Negotiate a direct path before any application permissions or payloads exist.
use crate::{
    model::Model,
    wire::{Msg, Wire},
};
use anyhow::{bail, ensure, Context, Result};
use linkloom_nat::{Offer, Prepared, Role, Scope};
use std::{
    net::SocketAddrV4,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

pub fn configure(m: &mut Model, sid: u32, value: &str) -> Result<()> {
    ensure!(
        m.sid == sid && !m.mini && !m.stopped && m.link.phase.is_empty(),
        "请断开当前连接后配置 UDP 直连"
    );
    let value = value.trim();
    m.udp_stun = if value.is_empty() {
        None
    } else {
        let addr: SocketAddrV4 = value
            .parse()
            .context("请填写获准使用的 STUN 公网 IPv4:端口")?;
        ensure!(
            linkloom_nat::valid_public_endpoint(addr),
            "STUN 须使用获准的公网 IPv4 与非特权端口"
        );
        Some(addr)
    };
    m.note(if m.udp_stun.is_some() {
        "已启用本次运行的 UDP 直连尝试；需对方也启用"
    } else {
        "已关闭 UDP 直连尝试"
    });
    Ok(())
}

pub fn upgrade(
    wire: &Wire,
    stun: SocketAddrV4,
    dial: bool,
    cancel: &AtomicBool,
) -> Result<Option<Wire>> {
    negotiate(wire, dial, cancel, || {
        let prepared = Prepared::bind(Scope::PublicV4)?;
        let offer = prepared.public_offer(stun, cancel)?;
        Ok((prepared, offer))
    })
}

// The existing Noise connection authenticates offers after human verification.
// Keep it alive during the bounded STUN/QUIC operations.
fn negotiate(
    wire: &Wire,
    dial: bool,
    cancel: &AtomicBool,
    prepare: impl FnOnce() -> Result<(Prepared, Offer)>,
) -> Result<Option<Wire>> {
    let end = AtomicBool::new(false);
    thread::scope(|s| {
        let ping = wire.heartbeats();
        let done = &end;
        s.spawn(move || {
            while !done.load(Ordering::Acquire) && !cancel.load(Ordering::Acquire) {
                let _ = ping.try_send(Msg::Ping);
                for _ in 0..10 {
                    if done.load(Ordering::Acquire) || cancel.load(Ordering::Acquire) {
                        return;
                    }
                    thread::sleep(Duration::from_millis(70));
                }
            }
        });
        let result = (|| {
            let local = prepare().ok();
            let mut key = [0u8; 32];
            let secret =
                (dial && local.is_some() && getrandom::fill(&mut key).is_ok()).then_some(key);
            wire.send(Msg::UdpOffer(
                local.as_ref().map(|(_, o)| o.clone()),
                secret,
            ))?;
            let Msg::UdpOffer(other, key) = receive(wire, cancel, Duration::from_secs(5))? else {
                bail!("UDP 协商消息顺序错误")
            };
            ensure!(!dial || key.is_none(), "无效的 UDP 协商角色");
            let role = if dial {
                Role::Initiator
            } else {
                Role::Responder
            };
            let path = match (local, other, if dial { secret } else { key }) {
                (Some((p, _)), Some(peer), Some(key)) => p
                    .open(role, peer, &key, cancel)
                    .and_then(|path| Wire::udp(path, dial))
                    .ok(),
                _ => None,
            };
            wire.send(Msg::UdpReady(path.is_some()))?;
            wire.flush_control()?;
            match receive(wire, cancel, Duration::from_secs(18))? {
                Msg::UdpReady(true) => Ok(path),
                Msg::UdpReady(false) => Ok(None),
                _ => bail!("无效的 UDP 协商结果"),
            }
        })();
        end.store(true, Ordering::Release);
        result
    })
}

fn receive(wire: &Wire, cancel: &AtomicBool, limit: Duration) -> Result<Msg> {
    let start = Instant::now();
    while !cancel.load(Ordering::Acquire) && start.elapsed() < limit {
        match wire.rx.recv_timeout(Duration::from_millis(80)) {
            Ok(Msg::Ping) | Err(crossbeam_channel::RecvTimeoutError::Timeout) => (),
            result => return Ok(result?),
        }
    }
    bail!("UDP 协商已取消或超时")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{TcpListener, TcpStream};

    #[test]
    fn verified_relay_upgrade_and_fallback() -> Result<()> {
        for succeed in [false, true] {
            let listener = TcpListener::bind("127.0.0.1:0")?;
            let addr = listener.local_addr()?;
            let rg = |ok| {
                ensure!(ok, "simulated STUN unavailable");
                let p = Prepared::bind(Scope::LoopbackV4)?;
                let o = p.loopback_offer()?;
                Ok((p, o))
            };
            let pending = thread::spawn(move || -> Result<_> {
                let wire = Wire::open(listener.accept()?.0, false)?;
                let udp = negotiate(&wire, false, &AtomicBool::new(false), || rg(succeed))?;
                Ok((wire, udp))
            });
            let tcp = Wire::open(TcpStream::connect(addr)?, true)?;
            let a = negotiate(&tcp, true, &AtomicBool::new(false), || rg(true))?;
            let (peer_tcp, b) = pending.join().unwrap()?;
            assert_eq!(a.is_some(), succeed);
            assert_eq!(b.is_some(), succeed);
            let a = a.as_ref().unwrap_or(&tcp);
            let b = b.as_ref().unwrap_or(&peer_tcp);
            a.send(Msg::Chunk(5, vec![3; 61440]))?;
            let until = Instant::now() + Duration::from_secs(2);
            loop {
                match b.rx.recv_deadline(until)? {
                    Msg::Ping => (),
                    Msg::Chunk(5, bytes) => {
                        assert_eq!(bytes, vec![3; 61440]);
                        break;
                    }
                    _ => panic!("unexpected message on selected path"),
                }
            }
        }
        Ok(())
    }
}
