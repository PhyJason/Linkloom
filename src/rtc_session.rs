//! Host-only WebRTC upgrade inside a human-verified encrypted LAN pairing.
//! No public ICE servers, browser signaling endpoints, or extra permissions.
use crate::{model::Model, wire::{Msg, Wire}};
use anyhow::{bail, ensure, Result};
use crossbeam_channel::RecvTimeoutError;
use linkloom_rtc::{Answer, Offer, Path, MAX_SDP_BYTES};
use std::{
    net::Ipv4Addr,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

pub fn configure(m: &mut Model, sid: u32, enabled: bool) -> Result<()> {
    ensure!(m.sid == sid && !m.mini && !m.stopped && m.link.phase.is_empty(),
        "请断开当前连接后配置 WebRTC");
    ensure!(!enabled || m.config.encrypted, "请先启用直连文件加密");
    m.rtc_enabled = enabled;
    m.note(if enabled {
        "已启用本次运行的 WebRTC 直连尝试；两端都要开启，并使用加密局域网连接"
    } else {
        "已关闭 WebRTC 直连尝试"
    });
    Ok(())
}

#[cfg(test)]
pub fn sync_encryption(m: &mut Model) {
    if !m.config.encrypted {
        m.rtc_enabled = false;
    }
}

pub fn candidate(m: &Model, wire: &Wire) -> Option<(Ipv4Addr, Ipv4Addr)> {
    let local = |ip: Ipv4Addr| ip.is_private() || ip.is_link_local() || cfg!(test) && ip.is_loopback();
    wire.tcp_ipv4.filter(|&(a,b)| {
        m.rtc_enabled && m.link.encrypted && local(a) && local(b)
            && matches!(m.link.route.as_str(), "局域网" | "链路直连" | "USB4 / 雷电" | "直连")
    })
}

const SIGNAL_WAIT: Duration = Duration::from_secs(6);
const GATHER: Duration = Duration::from_secs(4);
const CONNECT: Duration = Duration::from_secs(7);
const COMMIT_WAIT: Duration = Duration::from_secs(17);

pub fn upgrade(wire: &Wire, endpoints: (Ipv4Addr, Ipv4Addr), dial: bool, cancel: &AtomicBool) -> Result<Option<Wire>> {
    upgrade_inner(wire, endpoints, dial, cancel, true)
}

fn upgrade_inner(
    wire: &Wire, endpoints: (Ipv4Addr, Ipv4Addr), dial: bool, cancel: &AtomicBool, available: bool,
) -> Result<Option<Wire>> {
    let done = AtomicBool::new(false);
    thread::scope(|s| {
        let ping = wire.heartbeats();
        let finished = &done;
        s.spawn(move || {
            while !finished.load(Ordering::Acquire) && !cancel.load(Ordering::Acquire) {
                let _ = ping.try_send(Msg::Ping);
                for _ in 0..10 {
                    if finished.load(Ordering::Acquire) || cancel.load(Ordering::Acquire) { return; }
                    thread::sleep(Duration::from_millis(60));
                }
            }
        });
        let result = (|| {
            let path = prepare(wire, endpoints, dial, cancel, available)?
                .and_then(|path| Wire::rtc(path, dial).ok());
            ensure!(!cancel.load(Ordering::Acquire), "WebRTC 协商已取消");
            wire.send(Msg::RtcReady(path.is_some()))?;
            wire.flush_control()?;
            match receive(wire, cancel, COMMIT_WAIT)? {
                Msg::RtcReady(true) => Ok(path),
                Msg::RtcReady(false) => Ok(None),
                _ => bail!("WebRTC 确认顺序错误"),
            }
        })();
        done.store(true, Ordering::Release);
        result
    })
}

fn prepare(wire: &Wire, (local, peer): (Ipv4Addr, Ipv4Addr), dial: bool,
           cancel: &AtomicBool, available: bool) -> Result<Option<Path>> {
    ensure!(!cancel.load(Ordering::Acquire), "WebRTC 协商已取消");
    if dial {
        let offer = available.then(|| Offer::new(local, peer, Instant::now() + GATHER)).and_then(Result::ok);
        ensure!(!cancel.load(Ordering::Acquire), "WebRTC 协商已取消");
        wire.send(Msg::RtcOffer(offer.as_ref().map(|o| o.sdp().to_owned())))?;
        let Msg::RtcAnswer(answer) = receive(wire, cancel, SIGNAL_WAIT)? else {
            bail!("WebRTC 应答顺序错误");
        };
        let answer = checked_sdp(answer);
        ensure!(!cancel.load(Ordering::Acquire), "WebRTC 协商已取消");
        Ok(offer.zip(answer).and_then(|(o, a)| o.connect(&a, Instant::now() + CONNECT).ok()))
    } else {
        let Msg::RtcOffer(offer) = receive(wire, cancel, SIGNAL_WAIT)? else {
            bail!("WebRTC 提议顺序错误");
        };
        let offer = checked_sdp(offer);
        let answer = offer.filter(|_| available)
            .and_then(|o| Answer::new(local, peer, &o, Instant::now() + GATHER).ok());
        ensure!(!cancel.load(Ordering::Acquire), "WebRTC 协商已取消");
        wire.send(Msg::RtcAnswer(answer.as_ref().map(|a| a.sdp().to_owned())))?;
        Ok(answer.and_then(|a| a.connect(Instant::now() + CONNECT).ok()))
    }
}

fn checked_sdp(value: Option<String>) -> Option<Zeroizing<String>> {
    value.map(Zeroizing::new).filter(|s| !s.is_empty() && s.len() <= MAX_SDP_BYTES)
}

fn receive(wire: &Wire, cancel: &AtomicBool, timeout: Duration) -> Result<Msg> {
    let until = Instant::now() + timeout;
    while Instant::now() < until && !cancel.load(Ordering::Acquire) {
        match wire.rx.recv_timeout(Duration::from_millis(75)) {
            Ok(Msg::Ping) | Err(RecvTimeoutError::Timeout) => {}
            r => return Ok(r?),
        }
    }
    bail!("WebRTC 协商已取消或超时")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{TcpListener, TcpStream};

    #[test]
    fn configure_and_sync_encryption_enforce_invariant() -> Result<()> {
        let app = Model::new(crate::model::Config {
            name: "Alpha".into(),
            dir: std::path::PathBuf::new(),
            visible: false,
            encrypted: false,
            side: crate::model::default_side(),
            password: crate::model::default_password(),
        });
        let mut m = app.lock().unwrap();
        let sid = m.sid;
        assert!(configure(&mut m, sid, true).is_err());
        assert!(!m.rtc_enabled);
        m.config.encrypted = true;
        configure(&mut m, sid, true)?;
        assert!(m.rtc_enabled);
        m.link.phase = "verify";
        assert!(configure(&mut m, sid, false).is_err());
        assert!(m.rtc_enabled);
        m.link.phase = "";
        m.config.encrypted = false;
        sync_encryption(&mut m);
        assert!(!m.rtc_enabled);
        configure(&mut m, sid, false)?;
        assert!(!m.rtc_enabled);
        Ok(())
    }

    #[test]
    fn datachannel_commit_or_tcp_fallback_preserves_wire_messages() -> Result<()> {
        for available in [true, false] {
            let endpoints = (Ipv4Addr::LOCALHOST, Ipv4Addr::LOCALHOST);
            let listener = TcpListener::bind("127.0.0.1:0")?;
            let addr = listener.local_addr()?;
            let responder = thread::spawn(move || -> Result<_> {
                let tcp = Wire::open(listener.accept()?.0, false)?;
                let upgraded = upgrade_inner(&tcp, endpoints, false, &AtomicBool::new(false), available)?;
                Ok((tcp, upgraded))
            });
            let tcp = Wire::open(TcpStream::connect(addr)?, true)?;
            let a = upgrade(&tcp, endpoints, true, &AtomicBool::new(false))?;
            let (old, b) = responder.join().unwrap()?;
            assert_eq!(a.is_some(), available);
            assert_eq!(b.is_some(), available);
            let a = a.as_ref().unwrap_or(&tcp);
            let b = b.as_ref().unwrap_or(&old);
            a.send(Msg::Chunk(5, vec![37; 61440]))?;
            let packet = receive(b, &AtomicBool::new(false), Duration::from_secs(3))?;
            assert!(matches!(packet, Msg::Chunk(5, data) if data == vec![37; 61440]));
            b.send(Msg::Stop(9))?;
            assert!(matches!(receive(a, &AtomicBool::new(false), Duration::from_secs(3))?, Msg::Stop(9)));
        }
        Ok(())
    }
}
