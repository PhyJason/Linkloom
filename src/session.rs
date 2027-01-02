#[cfg(windows)]
use crate::input::{self, InputEvent};
#[cfg(target_os = "android")]
use crate::mobile_kvm::Kvm;
use crate::{
    clip_sync,
    features::{self, Action, Capabilities},
    files::{self, Sink},
    lan,
    model::*,
    wire::{Msg, Wire},
};
use anyhow::{bail, ensure, Context, Result};
use crossbeam_channel::{bounded, select, Receiver, Sender};
use std::{
    net::{Ipv4Addr, TcpStream},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};

pub enum Target {
    Incoming(TcpStream),
    Direct {
        ip: Ipv4Addr,
        password: Option<String>,
    },
    Invite {
        server: String,
        secret: String,
        dial: bool,
        room: String,
        pin: String,
    },
    Relay {
        server: String,
        secret: String,
        dial: bool,
    },
}
// A fresh password only for this single relay admission. The subsequent
// human comparison and both control prompts are independent of this gate.
fn check_invite(
    w: &Wire,
    dial: bool,
    room: String,
    pin: String,
    cancel: &AtomicBool,
) -> Result<()> {
    let end = Instant::now() + Duration::from_secs(5);
    if dial {
        w.send(Msg::Invite(room.clone(), pin.clone()))?;
    }
    while !cancel.load(Ordering::Acquire) && Instant::now() < end {
        match w.rx.recv_timeout(Duration::from_millis(125)) {
            Ok(Msg::Granted) if dial => return Ok(()),
            Ok(Msg::Invite(r, p)) if !dial && r == room && p == pin => return w.send(Msg::Granted),
            Err(crossbeam_channel::RecvTimeoutError::Timeout) => continue,
            _ => bail!("设备 ID 或临时密码不匹配，请重新生成邀请"),
        }
    }
    bail!("邀请确认超时，请重新连接")
}

fn direct_error(ip: Ipv4Addr, e: std::io::Error) -> anyhow::Error {
    use std::io::ErrorKind::*;
    let hint=match e.kind(){
        ConnectionRefused=>"目标明确拒绝连接。请检查对端是否开启可见性、TCP 监听是否成功、端口是否被占用或存在拦截规则。",
        TimedOut|WouldBlock=>"连接超时。请确认两端 IP、访客网络或设备隔离，并在两端分别做连接诊断。",
        PermissionDenied=>"本机拒绝建立连接。请检查出站策略和安全软件的应用权限；入站修复不能覆盖阻止策略。",
        NetworkUnreachable|HostUnreachable|AddrNotAvailable=>"没有可用的网络路径。请检查目标网卡地址、子网或虚拟网络。",
        _=>"无法完成 TCP 连接，请检查对方是否在线，也可试试从对方发起。"
    };
    anyhow::anyhow!("TCP {ip}:{} · {hint}（系统：{e}）", lan::PORT)
}

fn eq_secret(a: &str, b: &str) -> bool {
    use sha2::{Digest, Sha256};
    let da = Sha256::digest(a.as_bytes());
    let db = Sha256::digest(b.as_bytes());
    let mut diff = 0u8;
    for (x, y) in da.iter().zip(db.iter()) {
        diff |= x ^ y;
    }
    diff == 0 && a.len() == b.len()
}

pub fn connect(app: &Shared, target: Target) -> Result<()> {
    connect_with_access(app, target, true)
}

pub(crate) fn connect_with_access(app: &Shared, target: Target, request_access: bool) -> Result<()> {
    let dial = !matches!(
        target,
        Target::Incoming(_)
            | Target::Relay { dial: false, .. }
            | Target::Invite { dial: false, .. }
    );
    let peer_ipv4 = match &target {
        Target::Direct { ip, .. } => Some(*ip),
        Target::Incoming(s) => s.peer_addr().ok().and_then(|a| match a {
            std::net::SocketAddr::V4(v) => Some(*v.ip()),
            _ => None,
        }),
        _ => None,
    };
    let dial_password = match &target {
        Target::Direct { password, .. } => password.clone().filter(|p| !p.is_empty()),
        _ => None,
    };
    let mut room_id = String::new();
    let mut password = String::new();
    let (addr, route) = match &target {
        Target::Incoming(s) => (s.peer_addr()?.ip().to_string(), "直连"),
        Target::Direct { ip, .. } => {
            ensure!(
                lan::internal(*ip),
                "请输入局域网、直连或虚拟网卡的 IPv4 地址"
            );
            (
                ip.to_string(),
                if lan::is_cgnat(*ip) {
                    "Tailscale"
                } else {
                    "直连"
                },
            )
        }
        Target::Relay { server, .. } => (server.clone(), "中继"),
        Target::Invite {
            server,
            secret,
            room,
            pin,
            ..
        } => {
            let server = server.trim();
            ensure!(
                server.len() <= 255
                    && server.contains(':')
                    && !server.contains(['@', '/', '\\'])
                    && !server.chars().any(char::is_whitespace),
                "请填写中继地址和端口"
            );
            ensure!(
                secret.trim().len() == 32 && secret.trim().bytes().all(|n| n.is_ascii_hexdigit()),
                "请输入中继实例的 32 位十六进制密钥"
            );
            let own = app.lock().unwrap().device_id.clone();
            if dial {
                ensure!(
                    valid_id(room.trim()) && room.trim() != own,
                    "请填写对方 9 位设备 ID"
                );
                ensure!(
                    pin.trim().len() == 8 && pin.trim().bytes().all(|n| n.is_ascii_digit()),
                    "请填写对方 8 位临时密码"
                );
                room_id = room.trim().to_owned();
                password = pin.trim().to_owned();
            } else {
                ensure!(valid_id(&own), "本机设备 ID 尚未就绪");
                room_id = own;
                password = random_digits(8)?;
            }
            (server.to_owned(), "中继")
        }
    };
    let app = app.clone();
    let cancel = Arc::new(AtomicBool::new(false));
    let (sender, cmd) = bounded(128);
    let encrypted = true;
    {
        let mut m = app.lock().unwrap();
        ensure!(!m.stopped && m.link.phase.is_empty(), "已有连接，请先断开");
        #[cfg(windows)]
        ensure!(!m.net_busy, "请等待本机网络检查结束再连接");
        if matches!(target, Target::Incoming(_)) {
            ensure!(m.config.visible, "接收已关闭");
        }
        if let Target::Direct { ip, .. } = &target {
            ensure!(
                !ip.is_loopback() && !m.nics.iter().any(|n| n.ip == addr),
                "请输入另一台电脑的地址"
            );
        }
        m.sid = m.sid.wrapping_add(1);
        m.last_error.clear();
        m.link = Link {
            room: room_id.clone(),
            invite: if dial {
                String::new()
            } else {
                password.clone()
            },
            encrypted,
            phase: "dial",
            addr,
            route: route.into(),
            cancel: cancel.clone(),
            sender: Some(sender),
            ..Default::default()
        };
    }
    thread::spawn(move || {
        let incoming = matches!(target, Target::Incoming(_));
        let run = || -> Result<()> {
            let s = match target {
                Target::Incoming(s) => s,
                Target::Direct { ip, .. } => {
                    TcpStream::connect_timeout(&(ip, lan::PORT).into(), Duration::from_secs(6))
                        .map_err(|e| direct_error(ip, e))?
                }
                Target::Invite {
                    server,
                    secret,
                    dial,
                    ..
                } => linkloom_relay::rendezvous_id(&server, &secret, dial, &cancel, &room_id)?,
                Target::Relay {
                    server,
                    secret,
                    dial,
                } => linkloom_relay::rendezvous(&server, &secret, dial, &cancel)?,
            };
            if cancel.load(Ordering::Relaxed) {
                return Ok(());
            }
            if let Ok(local) = s.local_addr() {
                let mut m = app.lock().unwrap();
                if m.link.route != "中继" {
                    if let Some(n) = m.nics.iter().find(|n| n.ip == local.ip().to_string()) {
                        m.link.route = n.route.clone();
                    } else if matches!(local.ip(), std::net::IpAddr::V4(v) if lan::is_cgnat(v))
                        || peer_ipv4.is_some_and(lan::is_cgnat)
                    {
                        m.link.route = "Tailscale".into();
                    }
                }
            }
            // Once paired the room and password are spent, even on failure.
            app.lock().unwrap().link.invite.clear();
            let wire = Wire::connect(s, dial, encrypted)
                .context("TCP 已连通，但握手失败。请检查版本或端口占用，不要关闭防火墙")?;
            if !room_id.is_empty() {
                check_invite(&wire, dial, room_id, password, &cancel)?;
            }
            run_session(&app, wire, cmd, dial, dial_password, request_access, &cancel)
        };
        let result = run();
        let mut m = app.lock().unwrap();
        for sent in [true, false] {
            m.finalize(sent, "连接中断");
        }
        m.sharing = None;
        m.clear_frame();
        #[cfg(target_os = "android")]
        crate::frame_changed();
        #[cfg(target_os = "android")]
        {
            m.gesture = None;
        }
        m.clip = Clip::default();
        m.clip_epoch = m.clip_epoch.wrapping_add(1);
        let failed_to_connect = m.link.phase != "ready" && !incoming;
        m.link = Link::default();
        if cancel.load(Ordering::Relaxed) {
            m.note("已断开连接");
        } else if let Err(e) = result {
            if failed_to_connect {
                m.last_error = e.to_string();
            }
            m.note(e.to_string());
        }
    });
    Ok(())
}
pub(crate) fn run_session(
    app: &Shared,
    mut wire: Wire,
    cmd: Receiver<Cmd>,
    dial: bool,
    dial_password: Option<String>,
    request_access: bool,
    cancel: &AtomicBool,
) -> Result<()> {
    let (name, encrypted, udp, rtc, local_password) = {
        let m = app.lock().unwrap();
        (
            m.config.name.clone(),
            m.link.encrypted,
            if m.link.route == "中继" && m.link.encrypted {
                m.udp_stun
            } else {
                None
            },
            crate::rtc_session::candidate(&m, &wire),
            m.config.password.clone(),
        )
    };
    let password = dial_password.filter(|pw| !pw.is_empty());
    let requesting = dial && encrypted && request_access && password.is_none();
    let password_access = dial && encrypted && request_access && password.is_some();
    let upgrade = udp.is_some() || rtc.is_some();
    let mobile = cfg!(target_os = "android");
    let account = if encrypted && (requesting || !dial)
        && app.lock().unwrap().link.route != "中继"
        && wire.tcp_ipv4.is_some_and(|(a,b)| lan::on_local_subnet(a,b))
    {
        app.lock().unwrap().account.for_pair()
    } else {
        None
    };
    let ask_account = requesting && account.is_some();
    let mut account_check = None;
    wire.send(if ask_account {
        Msg::RequestAccountAccess(name, mobile, upgrade)
    } else if requesting {
        Msg::RequestAccess(name, mobile, upgrade)
    } else if password_access {
        Msg::PasswordAccess(name, mobile)
    } else {
        Msg::Hello(name, encrypted, mobile)
    })?;
    let mut next = if dial { 1u32 } else { 2 };
    let mut peer_id = 0u32;
    let mut ready = false;
    let mut local_ok = requesting;
    let mut approving = false;
    let mut password_only = false;
    let mut peer_ok = false;
    let mut auth_sent = false;
    let mut auth_checked = false;
    let mut peer_upgrade = false;
    let mut probed = false;
    let mut negotiated = false;
    let mut hello = false;
    let start = Instant::now();
    let mut last = Instant::now();
    let mut ping = Instant::now();
    let mut sample_number = 0u32;
    let mut latency_supported = false;
    let mut latency_sample = None;
    let mut transfers = Transfers::default();
    let (worker_tx, worker_rx) = bounded(4);
    // Also clear the UI when the channel dies during a request.
    #[cfg(windows)]
    let _clear_unattended = ClearUnattendedSnapshot(app);
    let mut kvm = Kvm::default();
    let pulse = crossbeam_channel::tick(Duration::from_millis(25));
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Ok(());
        }
        ensure!(
            ready || start.elapsed() < Duration::from_secs(100),
            "配对超时，请重新连接"
        );
        ensure!(last.elapsed() < Duration::from_secs(7), "对方网络无响应");
        if ping.elapsed() > Duration::from_secs(1) {
            if ready && latency_supported && wire.input_room()>0 {
                sample_number = sample_number.wrapping_add(1);
                latency_sample = Some((sample_number, Instant::now()));
                wire.send(Msg::LatencyProbe(sample_number))?;
            } else {
                wire.send(Msg::Ping)?;
            }
            transfers.check_timeouts(app, &wire)?;
            ping = Instant::now();
        }
        kvm.poll(app, &wire)?;
        if let Some(result) = account_check.as_ref().and_then(|rx: &Receiver<bool>| match rx.try_recv() {
            Ok(matched) => Some(matched),
            Err(crossbeam_channel::TryRecvError::Disconnected) => Some(false),
            Err(crossbeam_channel::TryRecvError::Empty) => None,
        }) {
            if !dial && !local_ok && !ready {
                let mut m = app.lock().unwrap();
                if result && account.as_ref().zip(m.account.for_pair()).is_some_and(|(a,b)| Arc::ptr_eq(a, &b)) {
                    wire.send(if upgrade { Msg::ConfirmUdp } else { Msg::Confirm })?;
                    local_ok = true;
                    m.link.trusted = true;
                    m.link.confirmed = true;
                } else {
                    m.link.phase = "approve";
                }
            }
            if !dial { account_check = None; }
        }
        #[cfg(windows)]
        let local_events = if wire.input_room() > 0 && kvm.pending_input.is_none() {
            kvm.events.as_ref().filter(|_| !kvm.between && kvm.worker.as_ref().is_some_and(|t| !t.is_finished()))
                .cloned().unwrap_or_else(crossbeam_channel::never)
        } else {
            crossbeam_channel::never()
        };
        #[cfg(windows)]
        // Read-ahead may have pulled a button or direction-change out of the
        // channel. Drain it before newer samples even if a credit just opened.
        let input_credit = if kvm.events.is_some() {
            wire.input_credit()
        } else { crossbeam_channel::never() };
        #[cfg(target_os = "android")]
        let input_credit = crossbeam_channel::never::<()>();
        #[cfg(target_os = "android")]
        let local_events = crossbeam_channel::never::<crate::input::InputEvent>();
        select! {
            recv(pulse)->_=>{},
            recv(input_credit)->_=>{},
            recv(local_events)->event=>{
                #[cfg(windows)]
                if let Ok(event) = event { kvm.send_local_event(app, &wire, event)?; }
                #[cfg(target_os = "android")]
                let _ = event;
            },
            recv(cmd)->action=>{
                let action=action.context("会话已关闭")?;
                if !ready{
                    if hello && !password_only && matches!(action,Cmd::Confirm) && !local_ok && !auth_sent {
                        wire.send(if upgrade { Msg::ConfirmUdp } else { Msg::Confirm })?;
                        local_ok=true;
                        let mut m = app.lock().unwrap();
                        m.link.confirmed=true;
                        m.link.trusted=approving;
                    }
                }else{
                    let id=next;
                    next=next.checked_add(2).context("请重新连接")?;
                    match action{
                        Cmd::Extra(Action::Switch(old,slot))=>{
                            let valid = {
                                let m = app.lock().unwrap();
                                let view = &m.link.extra.view;
                                features::viewer(&m,old) && view.current != slot && usize::from(slot) < view.displays.len()
                            };
                            if valid && kvm.id==Some(old) && kvm.viewing {
                                kvm.request(app,&wire,id,"view".into(),Some((old,slot)))?;
                            }
                        }
                        #[cfg(windows)]
                        Cmd::Extra(Action::AudioConsent(id,on))=>{
                            if kvm.id==Some(id) && kvm.sender.is_some() && !kvm.lease.armed() {
                                kvm.audio.consent(app,&wire,id,on)?;
                            }
                        }
                        #[cfg(windows)]
                        Cmd::Extra(Action::AudioPlayback(id,on))=>{
                            if kvm.id==Some(id) && kvm.viewing && !kvm.lease.armed() {
                                kvm.audio.want_playback(app,&wire,id,on)?;
                            }
                        }
                        Cmd::Extra(a)=>{
                            if let Some((item,path))=features::command(app,&wire,id,a)? {
                                transfers.sent=Some(id);
                                transfers.source_override=Some(vec![path]);
                                wire.send(Msg::Offer(id,vec![item]))?;
                            }
                        }
                        Cmd::Send=>transfers.offer(app,&wire,id)?,
                        #[cfg(windows)]
                        Cmd::SendDrop(paths)=>{
                            if let Err(e) = transfers.offer_dropped(app,&wire,id,paths) {
                                app.lock().unwrap().note(e.to_string());
                            }
                        },
                        Cmd::Reply(i,ok)=>transfers.accept(app,&wire,i,ok)?,
                        Cmd::Cancel(i)=>transfers.cancel(app,&wire,i,"已取消",true)?,
                        Cmd::Request(side)=>kvm.request(app,&wire,id,side,None)?,
                        #[cfg(windows)]
                        Cmd::Permit(i,ok)=>kvm.permit(app,&wire,i,ok)?,
                        #[cfg(windows)]
                        Cmd::Unattended(on)=>kvm.unattended(app,&wire,on)?,
                        #[cfg(target_os="android")]
                        Cmd::HostPermit(i,ok,touch)=>kvm.permit(app,&wire,i,ok,touch)?,
                        #[cfg(windows)]
                        Cmd::Navigate(i,nav)=>{
                            let allowed=app.lock().unwrap().sharing.as_ref().is_some_and(|k|k.id==i&&k.side=="phone"&&k.phase=="sending"&&k.touch);
                            if allowed && wire.input_room()>0 {wire.send(Msg::Navigate(i,nav))?;}
                        }
                        #[cfg(windows)]
                        Cmd::Touch(i,g)=>{
                            let allowed=app.lock().unwrap().sharing.as_ref().is_some_and(|k|k.id==i&&k.side=="phone"&&k.phase=="sending"&&k.touch);
                            if allowed && (32..=1500).contains(&g.ms) && wire.input_room()>0 {
                                wire.send(Msg::Touch(i,g))?;
                            }
                        }
                        Cmd::Stop(i)=>{
                            kvm.stop(app,&wire,if i==0{kvm.id.unwrap_or(0)}else{i},true)?;
                            #[cfg(windows)]
                            if i==0 {
                                kvm.revoke_unattended(app,&wire,"已关闭临时无人值守")?;
                            }
                        }
                        #[cfg(windows)]
                        Cmd::ViewInput(i,e)=>{
                            let allowed={
                                let m=app.lock().unwrap();
                                m.sharing.as_ref().is_some_and(|k|k.id==i&&k.side=="view"&&k.phase=="sending")
                                    && features::desktop_input_allowed(&m, &e)
                                    && (!matches!(e, InputEvent::Unicode(_)) || features::viewer(&m, i))
                            };
                            if allowed && !matches!(e,InputEvent::Begin|InputEvent::Move{..}) {
                                // Dropping only the point would click at a stale position.
                                if wire.input_room()==0 {
                                    kvm.stop(app,&wire,i,true)?;
                                    app.lock().unwrap().note("输入队列拥堵，已停止远程桌面");
                                } else {
                                    wire.send(Msg::Event(i,e))?;
                                }
                            }
                        }
                        Cmd::Clip(on)=>{
                            if !clip_sync::permissions(app,&wire,true,on)?{transfers.disable_clip(app,&wire)?;}
                        },
                        #[cfg(windows)]
                        Cmd::Copied(epoch,content)=>{
                            let valid={let m=app.lock().unwrap();m.clip.enabled && m.clip_epoch==epoch};
                            if valid{
                                let result=match content{
                                    crate::clipboard::Content::Text(s)=>clip_sync::send_text(&wire,s),
                                    crate::clipboard::Content::Files(paths)=>transfers.offer_clip(app,&wire,id,paths),
                                };
                                if let Err(e)=result{app.lock().unwrap().note(e.to_string());}
                            }
                        }
                        #[cfg(target_os="android")]
                        Cmd::Text(s)=>if app.lock().unwrap().clip.enabled {
                            if let Err(e)=clip_sync::send_text(&wire,s){app.lock().unwrap().note(e.to_string());}
                        },
                        #[cfg(target_os="android")]
                        Cmd::MobileEvent(i,e)=>if kvm.id==Some(i) {
                            let allowed = {
                                let m = app.lock().unwrap();
                                m.sharing.as_ref().is_some_and(|s|s.phase=="sending"
                                    && (s.side!="view" || features::desktop_input_allowed(&m, &e)))
                                    && (!matches!(e,crate::input::InputEvent::Unicode(_)) || features::viewer(&m,i))
                            };
                            if !allowed { continue; }
                            if wire.input_room()==0 {
                                kvm.stop(app,&wire,i,true)?;
                            } else {
                                wire.send(Msg::Event(i,e))?;
                            }
                        },
                        Cmd::Confirm=>{}
                    }
                }
            }
            recv(worker_rx)->event=>{
                match event?{
                    Work::Done(id)=>if transfers.sent==Some(id){
                        transfers.upload_done=true;
                        if transfers.saved{transfers.finish(app,id,"完成");}
                    },
                    Work::Failed(id,reason)=>transfers.cancel(app,&wire,id,&reason,true)?,
                }
            }
            recv(wire.rx)->msg=>{
                let msg=msg.context("对方已断开连接")?;
                last=Instant::now();
                match msg{
                    Msg::RequestAccess(ref name, mobile, upgrade) | Msg::RequestAccountAccess(ref name, mobile, upgrade)
                        if !dial && encrypted && !hello && valid_name(name)=>{
                        let try_account = account.as_ref()
                            .filter(|_| matches!(msg, Msg::RequestAccountAccess(..)));
                        if let Some(identity) = try_account {
                            wire.send(Msg::CheckAccount)?;
                            account_check = Some(crate::account::verify_pair(app, identity.clone(), wire.account_channel.clone(), false));
                        }
                        let mut m = app.lock().unwrap();
                        m.link.mobile = mobile;
                        m.link.peer = name.clone();
                        m.link.code = wire.code.clone();
                        m.link.phase = if try_account.is_some() { "accountCheck" } else { "approve" };
                        approving = true;
                        hello = true;
                        peer_ok = true;
                        peer_upgrade = upgrade;
                    }
                    Msg::PasswordAccess(name, mobile) if !dial && encrypted && !hello && valid_name(&name)=>{
                        let mut m = app.lock().unwrap();
                        m.link.mobile = mobile;
                        m.link.peer = name;
                        password_only = true;
                        hello = true;
                    }
                    Msg::Hello(name,mode,mobile) if !hello && valid_name(&name)=>{
                        ensure!(mode==encrypted,"连接版本不兼容：请将两台设备都更新到最新版");
                        let send_pw = if dial { password.as_ref().cloned() } else { None };
                        {
                            let mut m=app.lock().unwrap();
                            m.link.mobile=mobile;
                            m.link.peer=name;
                            m.link.code=wire.code.clone();
                            if send_pw.is_none() {
                                m.link.phase=if requesting { "awaitApproval" } else { "verify" };
                            }
                        }
                        hello=true;
                        if let Some(pw) = send_pw {
                            auth_sent = true;
                            wire.send(Msg::AuthPassword(pw))?;
                        }
                    }
                    Msg::CheckAccount if dial && hello && ask_account && !ready && account_check.is_none()=>{
                        if let Some(identity) = &account {
                            account_check = Some(crate::account::verify_pair(app, identity.clone(), wire.account_channel.clone(), true));
                        }
                    }
                    Msg::Ping if hello=>{},
                    Msg::LatencyProbe(seq) if negotiated && latency_supported=>{
                        if wire.input_room()>0 { wire.send(Msg::LatencyEcho(seq))?; }
                    }
                    Msg::LatencyEcho(seq) if negotiated && latency_supported=>{
                        if latency_sample.is_some_and(|(expected,_)| expected==seq) {
                            if let Some((_,sent)) = latency_sample.take() {
                                app.lock().unwrap().link.round_trip_ms =
                                    Some(sent.elapsed().as_millis().min(u128::from(u32::MAX)) as u32);
                            }
                        }
                    },
                    Msg::AuthPassword(pw) if !dial && encrypted && hello && !approving && !ready && !auth_checked=>{
                        auth_checked = true;
                        if usable_password(&local_password) && eq_secret(&pw, &local_password) {
                            wire.send(Msg::AuthResult(true))?;
                            local_ok = true;
                            peer_ok = true;
                            let mut m = app.lock().unwrap();
                            m.link.trusted = true;
                            m.link.confirmed = true;
                        } else {
                            thread::sleep(Duration::from_millis(250));
                            let _ = wire.send(Msg::AuthResult(false));
                            let _ = wire.flush_control();
                            bail!("连接密码错误");
                        }
                    }
                    Msg::AuthResult(ok) if dial && hello && !ready && auth_sent=>{
                        if ok {
                            local_ok = true;
                            peer_ok = true;
                            let mut m = app.lock().unwrap();
                            m.link.trusted = true;
                            m.link.confirmed = true;
                        } else {
                            bail!("连接密码错误");
                        }
                    }
                    Msg::Confirm | Msg::ConfirmUdp if hello && !peer_ok && !password_only && !auth_sent=>{
                        peer_ok=true;
                        peer_upgrade=matches!(msg, Msg::ConfirmUdp);
                        if requesting {
                            let mut m = app.lock().unwrap();
                            m.link.trusted=true;
                            m.link.confirmed=true;
                        }
                    }
                    _ if !ready=>bail!("连接尚未获授权，已断开"),
                    Msg::Saved(0) if !probed=>{
                        probed=true;
                        wire.send(Msg::Capabilities(Capabilities::local(encrypted)))?;
                    }
                    Msg::Capabilities(mut caps) if probed && !negotiated=>{
                        let mut m=app.lock().unwrap();
                        caps.shelf &= encrypted;
                        caps.desktop &= !m.link.mobile;
                        caps.audio &= cfg!(windows) && encrypted && caps.desktop;
                        caps.h264_video &= cfg!(all(windows, target_env = "msvc")) && encrypted && caps.desktop;
                        latency_supported=caps.latency_probe;
                        m.link.extra.caps=caps;
                        negotiated=true;
                    }
                    Msg::Chat(text)=>app.lock().unwrap().link.extra.receive_chat(text)?,
                    Msg::Shelf(id,items)=>{
                        if id!=0 {validate_id(id,&mut peer_id,dial)?;}
                        app.lock().unwrap().link.extra.receive_shelf(id,items)?;
                    }
                    Msg::Fetch(id,generation,slot) if negotiated && encrypted=>{
                        validate_id(id,&mut peer_id,dial)?;
                        features::incoming_fetch(app,&wire,id,generation,slot)?;
                        let auto_pick = {
                            let m = app.lock().unwrap();
                            m.link.trusted.then_some(m.link.extra.pick).flatten()
                        };
                        if let Some(pick) = auto_pick {
                            let offer_id = next;
                            next = next.checked_add(2).context("请重新连接")?;
                            if let Some((item, path)) =
                                features::command(app, &wire, offer_id, Action::AnswerFetch(pick.id, true))?
                            {
                                transfers.sent = Some(offer_id);
                                transfers.source_override = Some(vec![path]);
                                wire.send(Msg::Offer(offer_id, vec![item]))?;
                            }
                        }
                    }
                    Msg::FetchResult(id,approved) if negotiated && encrypted=>{
                        let mut m=app.lock().unwrap();
                        if id!=0 && m.link.extra.waiting==id{
                            m.link.extra.waiting=0;
                            if !approved {m.note("取件未获同意，或对方暂时无法发送");}
                        }
                    }
                    Msg::Displays(id,labels,current) if negotiated=>{
                        let mut m=app.lock().unwrap();
                        if kvm.viewing && kvm.id==Some(id) && m.link.extra.caps.desktop {
                            ensure!(labels.len()<=32 && usize::from(current)<labels.len()
                                && labels.iter().all(|s|!s.is_empty() && s.len()<=96 && !s.chars().any(char::is_control)),
                                "无效显示器列表");
                            let view=&mut m.link.extra.view;
                            view.displays=labels;
                            view.current=current;
                        }
                    }
                    #[cfg(windows)]
                    Msg::SwitchDisplay(id,old,slot) if negotiated=>{
                        validate_id(id,&mut peer_id,dial)?;
                        kvm.switch_display(app,&wire,id,old,slot)?;
                    }
                    #[cfg(windows)]
                    Msg::Quality(id,quality) if negotiated && kvm.id==Some(id)=>{
                        if let Some(sender)=kvm.sender.as_ref(){
                            sender.set_quality(quality);
                            app.lock().unwrap().link.extra.view.quality=quality;
                        }
                    }
                    Msg::Quality(..) if negotiated=>{},
                    #[cfg(windows)]
                    Msg::FrameRate(id, rate) if negotiated => kvm.set_frame_rate(app, &wire, id, rate),
                    #[cfg(not(windows))]
                    Msg::FrameRate(id, rate) if negotiated => kvm.set_frame_rate(app, id, rate),
                    #[cfg(windows)]
                    Msg::Bitrate(id, rate) if negotiated=>{
                        let changed = if let Some(sender) = kvm.sender.as_ref().filter(|_| kvm.id == Some(id)) {
                            let mut m = app.lock().unwrap();
                            if !m.stopped && m.link.extra.caps.video_bitrate
                                && m.sharing.as_ref().is_some_and(|s| s.id == id && s.side == "view" && s.phase == "receiving")
                            {
                                let prev = m.link.extra.view.bitrate;
                                sender.set_bitrate(rate);
                                m.link.extra.view.bitrate = rate;
                                prev != rate
                            } else {
                                false
                            }
                        } else {
                            false
                        };
                        #[cfg(all(windows, target_env = "msvc"))]
                        if changed {
                            kvm.h264.reconfigure(app, &wire, id, kvm.sender.as_ref());
                        }
                        #[cfg(not(all(windows, target_env = "msvc")))]
                        let _ = changed;
                    }
                    Msg::Bitrate(..) if negotiated=>{},
                    #[cfg(windows)]
                    Msg::Resolution(id, resolution) if negotiated=>{
                        let changed = if let Some(sender) = kvm.sender.as_ref().filter(|_| kvm.id == Some(id)) {
                            let mut m = app.lock().unwrap();
                            if m.link.extra.caps.resolution && !m.stopped
                                && m.sharing.as_ref().is_some_and(|s| s.id == id && s.side == "view" && s.phase == "receiving")
                            {
                                let prev = m.link.extra.view.resolution;
                                sender.set_resolution(resolution);
                                m.link.extra.view.resolution = resolution;
                                prev != resolution
                            } else {
                                false
                            }
                        } else {
                            false
                        };
                        #[cfg(all(windows, target_env = "msvc"))]
                        if changed {
                            kvm.h264.reconfigure(app, &wire, id, kvm.sender.as_ref());
                        }
                        #[cfg(not(all(windows, target_env = "msvc")))]
                        let _ = changed;
                    }
                    Msg::Resolution(..) if negotiated=>{},
                    #[cfg(windows)]
                    Msg::PictureMode(id,mode) if negotiated=>{
                        if let Some(sender) = kvm.sender.as_ref().filter(|_| kvm.id == Some(id)) {
                            let mut m = app.lock().unwrap();
                            if m.link.extra.caps.picture_mode {
                                sender.set_mode(mode);
                                m.link.extra.view.picture_mode = mode;
                            }
                        }
                    }
                    #[cfg(windows)]
                    Msg::AudioWant(id,on) if negotiated=>{
                        if kvm.id==Some(id) && kvm.sender.is_some() && !kvm.lease.armed() {
                            kvm.audio.peer_wants(app,&wire,id,on)?;
                        }
                    }
                    #[cfg(windows)]
                    Msg::AudioStatus(id,on) if negotiated=>{
                        if kvm.id==Some(id) && kvm.viewing && !kvm.lease.armed() {
                            kvm.audio.peer_status(app,&wire,id,on)?;
                        }
                    }
                    #[cfg(windows)]
                    Msg::AudioFrame(id,data) if negotiated=>{
                        if kvm.id==Some(id) && kvm.viewing && !kvm.lease.armed() {
                            kvm.audio.packet(app,id,data)?;
                        }
                    }
                    #[cfg(not(windows))]
                    Msg::AudioWant(..) | Msg::AudioStatus(..) | Msg::AudioFrame(..) if negotiated=>{},
                    #[cfg(all(windows, target_env = "msvc"))]
                    Msg::VideoRtcOffer { id, gen, profile, width, height, fps, sdp } if negotiated => {
                        kvm.h264.on_offer(app, &wire, id, gen, profile, width, height, fps, sdp)?;
                    }
                    #[cfg(all(windows, target_env = "msvc"))]
                    Msg::VideoRtcAnswer { id, gen, sdp } if negotiated => {
                        kvm.h264.on_answer(app, id, gen, sdp, kvm.sender.as_ref());
                    }
                    #[cfg(all(windows, target_env = "msvc"))]
                    Msg::VideoRtcFallback { id, gen } if negotiated => {
                        kvm.h264.on_fallback(app, id, gen, kvm.sender.as_ref());
                    }
                    #[cfg(not(all(windows, target_env = "msvc")))]
                    Msg::VideoRtcOffer { id, gen, .. } if negotiated => {
                        wire.send(Msg::VideoRtcAnswer { id, gen, sdp: None })?;
                    }
                    #[cfg(not(all(windows, target_env = "msvc")))]
                    Msg::VideoRtcAnswer { .. } | Msg::VideoRtcFallback { .. } if negotiated => {}
                    Msg::Clip(on)=>if !clip_sync::permissions(app,&wire,false,on)?{transfers.disable_clip(app,&wire)?;},
                    Msg::Text(s)=>clip_sync::received_text(app,s),
                    Msg::Return(id)=>kvm.rearm(app,&wire,id)?,
                    Msg::ClipboardFiles(id,items)=>{
                        validate_id(id,&mut peer_id,dial)?;
                        transfers.clip_incoming(app,&wire,id,items)?;
                    }
                    Msg::Control(id,side)=>{
                        validate_id(id,&mut peer_id,dial)?;
                        kvm.incoming(app,&wire,id,side)?;
                    }
                    Msg::Allow(id)=>kvm.begin(app,&wire,id)?,
                    #[cfg(windows)]
                    Msg::PhoneAllow(id,touch)=>kvm.phone_allowed(app,id,touch),
                    #[cfg(target_os="android")]
                    Msg::Touch(id,gesture)=>kvm.touch(app,id,gesture),
                    #[cfg(target_os="android")]
                    Msg::Navigate(id,nav)=>kvm.navigate(app,id,nav),
                    Msg::Event(_,crate::input::InputEvent::Unicode(_)) if !negotiated || !app.lock().unwrap().link.extra.caps.viewer=>bail!("输入能力未协商"),
                    Msg::Event(id,e)=>kvm.event(app,&wire,id,e)?,
                    Msg::Picture{id,..}=>{
                        if kvm.id==Some(id) && kvm.viewing {
                            if let Some(frame)=kvm.decoder.push(msg)?{
                                #[cfg(windows)]
                                let cursor = (frame.x, frame.y);
                                let mut m = app.lock().unwrap();
                                m.frame = Some(frame);
                                #[cfg(windows)]
                                {
                                    m.last_cursor = cursor;
                                    m.frame_cursor = None;
                                    let wake = m.frame_wake.clone();
                                    drop(m);
                                    if let Some(wake) = wake { wake.post(); }
                                }
                                #[cfg(target_os="android")]
                                {
                                    drop(m);
                                    crate::frame_changed();
                                }
                            }
                        }
                    }
                    #[cfg(windows)]
                    Msg::FramePulse { id, x, y } if negotiated => {
                        if kvm.id == Some(id) && kvm.viewing {
                            let mut m = app.lock().unwrap();
                            if m.link.extra.caps.frame_pulse && !m.mini && m.sharing.as_ref()
                                .is_some_and(|s| s.id == id && s.phase == "sending" && s.side == "view")
                            {
                                m.last_cursor = (x, y);
                                if let Some(frame) = m.frame.as_mut() {
                                    (frame.x, frame.y) = (x, y);
                                } else if m.frame_tag.is_some() {
                                    m.frame_cursor = Some((x, y));
                                } else {
                                    continue;
                                }
                                let wake = m.frame_wake.clone();
                                drop(m);
                                if let Some(wake) = wake { wake.post(); }
                            }
                        }
                    }
                    #[cfg(target_os="android")]
                    Msg::FramePulse { id, x, y } if negotiated => {
                        if kvm.id == Some(id) && kvm.viewing {
                            let mut m = app.lock().unwrap();
                            if m.link.extra.caps.frame_pulse && m.sharing.as_ref()
                                .is_some_and(|s| s.id == id && s.phase == "sending" && s.side == "view")
                            {
                                if let Some(frame) = m.frame.as_mut() {
                                    (frame.x, frame.y) = (x, y);
                                } else {
                                    m.frame = Some(crate::video::Frame { jpeg: Vec::new(), x, y });
                                }
                                drop(m);
                                crate::frame_changed();
                            }
                        }
                    }
                    Msg::Stop(id)=>kvm.stop(app,&wire,id,false)?,
                    Msg::Offer(id,items)=>{
                        validate_id(id,&mut peer_id,dial)?;
                        if transfers.receiving.is_some(){
                            wire.send(Msg::Cancel(id))?;
                        }else{
                            let job=Job::new(id,items)?;
                            transfers.receiving=Some(id);
                            let trusted = {
                                let mut m = app.lock().unwrap();
                                m.incoming = Some(job);
                                m.link.trusted
                            };
                            if trusted {
                                transfers.accept(app, &wire, id, true)?;
                            }
                        }
                    }
                    Msg::Accept(id)=>transfers.upload(app,&wire,id,worker_tx.clone())?,
                    Msg::Chunk(id,_)|Msg::End(id,_)=>{
                        if transfers.receiving==Some(id){
                            if let Err(e)=transfers.receive(app,&wire,msg){transfers.cancel(app,&wire,id,&e.to_string(),true)?;}
                        }
                    }
                    Msg::Saved(id) if transfers.sent==Some(id) && transfers.upload_stop.is_some()=>{
                        let done=app.lock().unwrap().outgoing.as_ref().is_some_and(|j|j.index==j.items.len());
                        if done{
                            transfers.saved=true;
                            if transfers.upload_done{transfers.finish(app,id,"完成");}
                        }
                    }
                    Msg::Cancel(id)=>transfers.cancel(app,&wire,id,"对方拒绝或取消了传输",false)?,
                    Msg::Saved(_)=>{},
                    _=>bail!("收到无效的会话消息"),
                }
            }
        }
        if !ready && local_ok && peer_ok {
            let mut checked_udp = false;
            let mut checked_rtc = false;
            if let Some(endpoints) = rtc.filter(|_| peer_upgrade) {
                {
                    let mut m = app.lock().unwrap();
                    m.link.phase = "dial";
                    m.note("正在协商 WebRTC 直连");
                }
                if let Some(path) = crate::rtc_session::upgrade(&wire, endpoints, dial, cancel)? {
                    wire = path;
                    app.lock().unwrap().link.route = "WebRTC 直连".into();
                    #[cfg(all(windows, target_env = "msvc"))]
                    kvm.h264.set_endpoints(Some(endpoints));
                }
                checked_rtc = true;
                last = Instant::now();
                ping = last;
            } else if let Some(stun) = udp.filter(|_| peer_upgrade) {
                app.lock().unwrap().note("正在尝试 UDP 直连");
                if let Some(path) = crate::udp_session::upgrade(&wire, stun, dial, cancel)? {
                    wire = path;
                    app.lock().unwrap().link.route = "UDP 直连".into();
                }
                checked_udp = true;
                let now = Instant::now();
                last = now;
                ping = now;
            }
            if cancel.load(Ordering::Acquire) {
                return Ok(());
            }
            ready = true;
            // A real transfer ID is never zero. v0.6 ignores Saved(0) as
            // a stale receipt; only send new variants after a mutual probe.
            // Probe *after* any UDP upgrade, never during verification.
            wire.send(Msg::Saved(0))?;
            let mut m = app.lock().unwrap();
            m.link.phase = "ready";
            let note = if m.link.route == "WebRTC 直连" {
                "已连接 · WebRTC 直连"
            } else if checked_rtc {
                "已连接 · TCP"
            } else if m.link.route == "UDP 直连" {
                "已连接 · UDP 直连"
            } else if checked_udp {
                "已连接 · 中继"
            } else {
                "已连接"
            };
            m.note(note);
            let trusted = m.link.trusted;
            drop(m);
            if trusted {
                clip_sync::permissions(app, &wire, true, true)?;
            }
        }
    }
}
fn validate_id(id: u32, previous: &mut u32, dial: bool) -> Result<()> {
    ensure!(id > *previous && id % 2 == u32::from(!dial), "请求序号无效");
    *previous = id;
    Ok(())
}

enum Work {
    Done(u32),
    Failed(u32, String),
}
// Each direction has its own timer: a busy upload must not mask a stalled
// download, and pings are not proof of progress or a final Saved receipt.
#[derive(Default)]
struct Progress {
    sample: Option<(u32, u64, usize, &'static str)>,
    since: Option<Instant>,
}
impl Progress {
    fn expired(&mut self, job: Option<&Job>) -> Option<u32> {
        let current = job.map(|j| (j.id, j.done, j.index, j.phase));
        if current != self.sample {
            self.sample = current;
            self.since = Some(Instant::now());
        }
        let j = job?;
        let limit = if j.phase == "wait" { 120 } else { 60 };
        (self.since?.elapsed() >= Duration::from_secs(limit)).then_some(j.id)
    }
}
#[derive(Default)]
struct Transfers {
    source_override: Option<Vec<std::path::PathBuf>>,
    received: Vec<std::path::PathBuf>,
    clip_sequence: u32,
    clipboard_total: u64,
    sent: Option<u32>,
    receiving: Option<u32>,
    upload_stop: Option<Arc<AtomicBool>>,
    sink: Option<Sink>,
    upload_done: bool,
    saved: bool,
    sending_progress: Progress,
    receiving_progress: Progress,
}
impl Drop for Transfers {
    fn drop(&mut self) {
        if let Some(stop) = self.upload_stop.take() {
            stop.store(true, Ordering::Relaxed);
        }
    }
}
impl Transfers {
    fn disable_clip(&mut self, app: &Shared, w: &Wire) -> Result<()> {
        let ids = {
            let m = app.lock().unwrap();
            [m.incoming.as_ref(), m.outgoing.as_ref()]
                .map(|job| job.filter(|j| j.clipboard).map(|j| j.id))
        };
        for id in ids.into_iter().flatten() {
            self.cancel(app, w, id, "已停止剪贴板传输", true)?;
        }
        Ok(())
    }
    #[cfg(windows)]
    fn offer_clip(
        &mut self,
        app: &Shared,
        w: &Wire,
        id: u32,
        paths: Vec<std::path::PathBuf>,
    ) -> Result<()> {
        ensure!(
            !app.lock().unwrap().link.mobile,
            "向手机发送文件请使用普通发送"
        );
        ensure!(self.sent.is_none(), "正在发送中，请结束后重新复制");
        let items = files::describe(&paths)?;
        let mut job = Job::new(id, items.clone())?;
        ensure!(
            job.total <= clip_sync::LIMIT,
            "剪贴板文件超过 1 GiB，请手动发送"
        );
        job.clipboard = true;
        w.send(Msg::ClipboardFiles(id, items))?;
        self.sent = Some(id);
        self.source_override = Some(paths);
        let mut m = app.lock().unwrap();
        m.outgoing = Some(job);
        m.note("正在同步复制的文件");
        Ok(())
    }
    fn clip_incoming(
        &mut self,
        app: &Shared,
        w: &Wire,
        id: u32,
        items: Vec<files::Item>,
    ) -> Result<()> {
        let enabled = {
            let m = app.lock().unwrap();
            m.clip.enabled && !m.link.mobile
        };
        if !enabled || cfg!(target_os = "android") || self.receiving.is_some() {
            return w.send(Msg::Cancel(id));
        }
        let mut job = Job::new(id, items)?;
        if job.total > clip_sync::LIMIT {
            return w.send(Msg::Cancel(id));
        }
        job.clipboard = true;
        let auto = clip_sync::can_auto_accept(&job.items)
            && self.clipboard_total + job.total <= 4 * clip_sync::LIMIT;
        if !auto && app.lock().unwrap().link.trusted {
            app.lock().unwrap().note("此文件未自动写入剪贴板，请改用普通文件传输");
            return w.send(Msg::Cancel(id));
        }
        self.receiving = Some(id);
        self.clip_sequence = clip_sync::sequence();
        if auto {
            self.clipboard_total += job.total;
        }
        app.lock().unwrap().incoming = Some(job);
        if auto {
            self.accept(app, w, id, true)?;
        }
        Ok(())
    }
    fn check_timeouts(&mut self, app: &Shared, w: &Wire) -> Result<()> {
        let expired = {
            let m = app.lock().unwrap();
            [
                self.sending_progress.expired(m.outgoing.as_ref()),
                self.receiving_progress.expired(m.incoming.as_ref()),
            ]
        };
        for id in expired.into_iter().flatten() {
            self.cancel(app, w, id, "等待确认或传输进度超时", true)?;
        }
        Ok(())
    }
    #[cfg(windows)]
    fn offer_dropped(&mut self, app: &Shared, w: &Wire, id: u32, paths: Vec<std::path::PathBuf>) -> Result<()> {
        ensure!(self.sent.is_none(), "当前正在发送，请完成后再拖入");
        let items = files::describe(&paths)?;
        let mut job = Job::new(id, items.clone())?;
        job.preserve_queue = true;
        let mut m = app.lock().unwrap();
        ensure!(m.link.trusted && !m.mini && !m.stopped && m.outgoing.is_none(),
            "连接已变化，请重新拖到对方设备");
        w.send(Msg::Offer(id, items))?;
        m.outgoing = Some(job);
        self.sent = Some(id);
        self.source_override = Some(paths);
        m.note("已向当前对端发送拖入的文件");
        Ok(())
    }
    fn offer(&mut self, app: &Shared, w: &Wire, id: u32) -> Result<()> {
        if self.sent.is_some() {
            return Ok(());
        }
        let items = {
            let mut m = app.lock().unwrap();
            if m.link.extra.published != 0 {
                m.note("请先撤回共享文件列表，再发送全部文件");
                return Ok(());
            }
            if m.packing || m.queue.is_empty() {
                m.note("请先选择文件，或等待文件夹打包完成");
                return Ok(());
            }
            let items = m.queue.clone();
            m.outgoing = Some(Job::new(id, items.clone())?);
            items
        };
        self.sent = Some(id);
        w.send(Msg::Offer(id, items))
    }
    fn upload(&mut self, app: &Shared, w: &Wire, id: u32, notify: Sender<Work>) -> Result<()> {
        if self.sent != Some(id) || self.upload_stop.is_some() {
            return Ok(());
        }
        let (items, paths) = {
            let mut m = app.lock().unwrap();
            m.outgoing.as_mut().unwrap().start();
            (
                m.outgoing.as_ref().unwrap().items.clone(),
                self.source_override.as_ref().unwrap_or(&m.paths).clone(),
            )
        };
        let stop = Arc::new(AtomicBool::new(false));
        self.upload_stop = Some(stop.clone());
        let app = app.clone();
        let tx = w.tx.clone();
        let sid = app.lock().unwrap().sid;
        thread::spawn(move || {
            let run = || -> Result<()> {
                for (path, item) in paths.iter().zip(items.iter()) {
                    let digest = files::send_file(path, item, |bytes| {
                        ensure!(!stop.load(Ordering::Relaxed), "已取消");
                        tx.send_timeout(Msg::Chunk(id, bytes.to_vec()), Duration::from_secs(5))
                            .context("发送超时")?;
                        let mut m = app.lock().unwrap();
                        if m.sid == sid {
                            if let Some(j) = m.outgoing.as_mut().filter(|j| j.id == id) {
                                j.done += bytes.len() as u64;
                            }
                        }
                        Ok(())
                    })?;
                    ensure!(!stop.load(Ordering::Relaxed), "已取消");
                    {
                        let mut m = app.lock().unwrap();
                        ensure!(m.sid == sid, "连接已更换");
                        if let Some(j) = m.outgoing.as_mut().filter(|j| j.id == id) {
                            j.index += 1;
                        }
                    }
                    tx.send_timeout(Msg::End(id, digest), Duration::from_secs(5))
                        .context("发送超时")?;
                }
                Ok(())
            };
            let _ = notify.send(match run() {
                Ok(_) => Work::Done(id),
                Err(e) => Work::Failed(id, e.to_string()),
            });
        });
        Ok(())
    }
    fn accept(&mut self, app: &Shared, w: &Wire, id: u32, ok: bool) -> Result<()> {
        if self.receiving != Some(id) || self.sink.is_some() {
            return Ok(());
        }
        if !ok {
            return self.cancel(app, w, id, "已拒绝", true);
        }
        let (dir, item) = {
            let mut m = app.lock().unwrap();
            let j = m.incoming.as_mut().unwrap();
            j.start();
            (
                m.config.dir.clone(),
                m.incoming.as_ref().unwrap().items[0].clone(),
            )
        };
        match Sink::new(&dir, &item) {
            Ok(sink) => {
                self.sink = Some(sink);
                w.send(Msg::Accept(id))
            }
            Err(e) => self.cancel(app, w, id, &e.to_string(), true),
        }
    }
    fn receive(&mut self, app: &Shared, w: &Wire, msg: Msg) -> Result<()> {
        match msg {
            Msg::Chunk(_, bytes) => {
                self.sink
                    .as_mut()
                    .context("未经同意的文件数据")?
                    .push(&bytes)?;
                app.lock().unwrap().incoming.as_mut().unwrap().done += bytes.len() as u64;
            }
            Msg::End(id, hash) => {
                let path = self
                    .sink
                    .take()
                    .context("未经同意的文件数据")?
                    .finish(hash)?;
                self.received.push(path.clone());
                let next = {
                    let mut m = app.lock().unwrap();
                    #[cfg(target_os = "android")]
                    m.exports.push(path.clone());
                    let j = m.incoming.as_mut().unwrap();
                    j.items[j.index].name =
                        path.file_name().unwrap().to_string_lossy().into_owned();
                    j.index += 1;
                    j.items.get(j.index).cloned()
                };
                if let Some(item) = next {
                    let dir = app.lock().unwrap().config.dir.clone();
                    self.sink = Some(Sink::new(&dir, &item)?);
                } else {
                    let auto = app.lock().unwrap().incoming.as_ref().unwrap().clipboard;
                    let received = std::mem::take(&mut self.received);
                    self.finish(app, id, "完成");
                    w.send(Msg::Saved(id))?;
                    clip_sync::received_files(app, received, auto, self.clip_sequence);
                }
            }
            _ => unreachable!(),
        }
        Ok(())
    }
    fn finish(&mut self, app: &Shared, id: u32, reason: &str) {
        if self.sent == Some(id) {
            if let Some(stop) = self.upload_stop.take() {
                stop.store(true, Ordering::Relaxed);
            }
            self.sent = None;
            self.source_override = None;
            self.upload_done = false;
            self.saved = false;
            app.lock().unwrap().finalize(true, reason);
        } else if self.receiving == Some(id) {
            self.receiving = None;
            self.sink = None;
            self.received.clear();
            app.lock().unwrap().finalize(false, reason);
        }
    }
    fn cancel(
        &mut self,
        app: &Shared,
        w: &Wire,
        id: u32,
        reason: &str,
        notify: bool,
    ) -> Result<()> {
        if self.sent == Some(id) || self.receiving == Some(id) {
            self.finish(app, id, reason);
            if notify {
                w.send(Msg::Cancel(id))?;
            }
        }
        Ok(())
    }
}

#[cfg(windows)]
struct ClearUnattendedSnapshot<'a>(&'a Shared);
#[cfg(windows)]
impl Drop for ClearUnattendedSnapshot<'_> {
    fn drop(&mut self) {
        if let Ok(mut m) = self.0.lock() {
            m.unattended_seconds = 0;
        }
    }
}

#[cfg(windows)]
#[derive(Default)]
struct Kvm {
    viewing: bool,
    decoder: crate::video::Decoder,
    sender: Option<crate::video::Sender>,
    audio: crate::audio_session::AudioSession,
    #[cfg(all(windows, target_env = "msvc"))]
    h264: crate::h264_session::H264Session,
    displays: Vec<crate::screen::MonitorChoice>,
    requested: Option<crate::screen::MonitorChoice>,
    id: Option<u32>,
    deadline: Option<Instant>,
    capturing: Option<Arc<AtomicBool>>,
    events: Option<Receiver<InputEvent>>,
    pending_input: Option<InputEvent>,
    injector: Option<input::Injector>,
    edge: bool,
    between: bool,
    worker: Option<thread::JoinHandle<()>>,
    lease: crate::unattended::Lease,
}
#[cfg(windows)]
impl Drop for Kvm {
    fn drop(&mut self) {
        if let Some(s) = self.capturing.take() {
            s.store(true, Ordering::Release);
        }
    }
}
#[cfg(windows)]
impl Kvm {
    fn reset_preserving_endpoints(&mut self) {
        #[cfg(all(windows, target_env = "msvc"))]
        let endpoints = self.h264.endpoints();
        *self = Self::default();
        #[cfg(all(windows, target_env = "msvc"))]
        self.h264.set_endpoints(endpoints);
    }
    fn setup(&mut self, app: &Shared, id: u32, phase: &'static str, side: String) -> Result<()> {
        self.edge = side.starts_with("edge-");
        ensure!(
            matches!(side.as_str(), "mobile" | "view" | "phone")
                || valid_side(side.strip_prefix("edge-").unwrap_or(&side)),
            "无效屏幕位置"
        );
        let phone = side == "phone";
        let mut m = app.lock().unwrap();
        m.clear_frame();
        m.link.extra.view = Default::default();
        if let Some(s) = &self.requested {
            m.link.extra.view.requested = s.label.clone();
        }
        m.sharing = Some(Sharing {
            id,
            phase,
            side,
            touch: false,
        });
        self.id = Some(id);
        self.deadline = Some(Instant::now() + Duration::from_secs(if phone { 120 } else { 60 }));
        Ok(())
    }
    fn request(&mut self, app: &Shared, w: &Wire, id: u32, side: String, switch: Option<(u32,u8)>) -> Result<()> {
        if let Some((old, slot)) = switch {
            // A switch is a new authorization with a fresh wire ID. Frames
            // and input queued for the old display cannot target the new one.
            self.reset_preserving_endpoints();
            self.setup(app, id, "asking", "view".into())?;
            return w.send(Msg::SwitchDisplay(id, old, slot));
        }
        if self.id.is_some()
            || app.lock().unwrap().link.mobile != (side == "phone")
            || side == "mobile"
        {
            return Ok(());
        }
        self.setup(app, id, "asking", side.clone())?;
        w.send(Msg::Control(id, side))
    }
    fn switch_display(&mut self, app: &Shared, w: &Wire, id: u32, old: u32, slot: u8) -> Result<()> {
        if self.id != Some(old) || self.sender.is_none() || self.lease.armed() {
            return w.send(Msg::Stop(id));
        }
        let target = self.displays.drain(..).nth(usize::from(slot));
        self.stop(app, w, old, false)?;
        let Some(target) = target else {return w.send(Msg::Stop(id))};
        self.requested = Some(target);
        self.setup(app, id, "offer", "view".into())?;
        if app.lock().unwrap().link.trusted {
            self.permit(app, w, id, true)?;
            return Ok(());
        }
        app.lock().unwrap().note("对方申请切换显示器，请重新确认共享范围");
        Ok(())
    }
    fn incoming(&mut self, app: &Shared, w: &Wire, id: u32, side: String) -> Result<()> {
        if self.id.is_some()
            || side == "phone"
            || (side != "view" && (side == "mobile") != app.lock().unwrap().link.mobile)
        {
            return w.send(Msg::Stop(id));
        }
        if side == "view" && self.lease.armed() && !self.unattended_allowed() {
            self.revoke_unattended(app, w, "授权已过期或当前不能共享，已关闭临时无人值守")?;
            // Do not fall through to authorization if the lease just expired
            // or the host moved to a protected desktop.
            return w.send(Msg::Stop(id));
        }
        let view = side == "view";
        self.setup(app, id, "offer", side)?;
        if app.lock().unwrap().link.trusted {
            self.permit(app, w, id, true)?;
            return Ok(());
        }
        if view && self.lease.approve_view(id, "view", Instant::now()) {
            self.permit(app, w, id, true)?;
            if self.lease.active(id) {
                app.lock()
                    .unwrap()
                    .note("本次临时授权已允许远程桌面；按 Esc 或点击停止立即关闭");
            }
        }
        Ok(())
    }
    fn unattended(&mut self, app: &Shared, w: &Wire, on: bool) -> Result<()> {
        if !on {
            return self.revoke_unattended(app, w, "已关闭临时无人值守");
        }
        let admissible = {
            let m = app.lock().unwrap();
            self.id.is_none() && m.sharing.is_none() && m.link.phase == "ready" && m.link.encrypted
        };
        let available = admissible && crate::unattended::environment_allowed();
        let mut m = app.lock().unwrap();
        if !available {
            m.note("仅可在已核验的加密连接中、且当前为解锁的普通桌面、没有活动控制时启用");
        } else if self.lease.arm(Instant::now()) {
            m.unattended_seconds = crate::unattended::WINDOW.as_secs() as u16;
            m.note("临时无人值守已开启：仅当前设备的一次远程桌面，最多 15 分钟");
        }
        Ok(())
    }
    fn unattended_allowed(&self) -> bool {
        self.lease.remaining(Instant::now()) != 0 && crate::unattended::environment_allowed()
    }
    fn revoke_unattended(&mut self, app: &Shared, w: &Wire, message: &'static str) -> Result<()> {
        if self.lease.armed() {
            if let Some(id) = self.lease.clear() {
                self.stop(app, w, id, true)?;
            }
            let mut m = app.lock().unwrap();
            m.unattended_seconds = 0;
            m.note(message);
        }
        Ok(())
    }
    fn permit(&mut self, app: &Shared, w: &Wire, id: u32, ok: bool) -> Result<()> {
        if self.id != Some(id) {
            return Ok(());
        }
        if !ok {
            return self.stop(app, w, id, true);
        }
        if self.lease.active(id) && !self.unattended_allowed() {
            return self.revoke_unattended(app, w, "当前不能安全共享，已关闭临时无人值守");
        }
        let (side, selection) = {
            let m = app.lock().unwrap();
            let Some(k) = m
                .sharing
                .as_ref()
                .filter(|k| k.id == id && k.phase == "offer")
            else {
                return Ok(());
            };
            (
                k.side.clone(),
                self.requested
                    .take()
                    .map_or_else(|| m.screen_selection.clone(), |d| d.id),
            )
        };
        let screen = if side == "view" {
            match crate::screen::Target::resolve(&selection) {
                Ok(screen) => Some(screen),
                Err(e) => {
                    self.stop(app, w, id, true)?;
                    app.lock().unwrap().note(e.to_string());
                    return Ok(());
                }
            }
        } else {
            None
        };
        {
            let mut m = app.lock().unwrap();
            let Some(k) = m
                .sharing
                .as_mut()
                .filter(|k| k.id == id && k.phase == "offer")
            else {
                return Ok(());
            };
            k.phase = "receiving";
            self.injector = Some(match &screen {
                Some(screen) => input::Injector::view(screen.clone()),
                None => input::Injector::new(k.side.trim_start_matches("edge-")),
            });
            m.link.extra.view.requested.clear();
            self.deadline = None;
        }
        w.send(Msg::Allow(id))?;
        if let Some(screen) = screen {
            if !self.lease.armed() && app.lock().unwrap().link.extra.caps.viewer {
                let choices = crate::screen::choices();
                if let Some(current) = choices.iter().position(|s| s.id == screen.id()).filter(|_| choices.len()<=32) {
                    let labels = choices.iter().map(|s| s.label.clone()).collect();
                    w.send(Msg::Displays(id, labels, current as u8))?;
                    self.displays = choices;
                }
            }
            let (smart, quick) = {
                let m = app.lock().unwrap();
                (m.link.extra.caps.frame_pulse, m.link.quick_video())
            };
            #[cfg(all(windows, target_env = "msvc"))]
            let h264_target = screen.clone();
            self.sender = Some(crate::video::Sender::start(id, w.video.clone(), screen, smart, quick));
            #[cfg(all(windows, target_env = "msvc"))]
            self.h264.start_host(app, w, id, h264_target, self.sender.as_ref());
        }
        Ok(())
    }
    fn phone_allowed(&mut self, app: &Shared, id: u32, touch: bool) {
        if self.id != Some(id) {
            return;
        }
        let mut m = app.lock().unwrap();
        if let Some(s) = m
            .sharing
            .as_mut()
            .filter(|s| s.side == "phone" && s.id == id && s.phase == "asking")
        {
            s.phase = "sending";
            s.touch = touch;
            self.viewing = true;
            self.deadline = None;
        }
    }
    fn set_frame_rate(&mut self, app: &Shared, w: &Wire, id: u32, rate: crate::video::FrameRate) {
        let Some(sender) = self.sender.as_ref().filter(|_| self.id == Some(id)) else {
            return;
        };
        let changed = {
            let mut m = app.lock().unwrap();
            if features::frame_rate_host(&m, id, "view", rate) {
                let prev = m.link.extra.view.frame_rate;
                sender.set_frame_rate(rate);
                m.link.extra.view.frame_rate = rate;
                prev != rate
            } else {
                false
            }
        };
        #[cfg(all(windows, target_env = "msvc"))]
        if changed {
            self.h264.reconfigure(app, w, id, self.sender.as_ref());
        }
        #[cfg(not(all(windows, target_env = "msvc")))]
        let _ = (w, changed);
    }
    fn begin(&mut self, app: &Shared, w: &Wire, id: u32) -> Result<()> {
        if self.id != Some(id) {
            return Ok(());
        }
        let (side, name) = {
            let mut m = app.lock().unwrap();
            let k = m.sharing.as_mut().unwrap();
            if k.phase != "asking" || k.side == "phone" {
                return Ok(());
            }
            k.phase = if self.edge { "armed" } else { "sending" };
            (
                k.side.trim_start_matches("edge-").to_string(),
                m.link.peer.clone(),
            )
        };
        self.deadline = None;
        if side == "view" {
            self.viewing = true;
            return w.send(Msg::Event(id, InputEvent::Begin));
        }
        self.start_capture(app, side, name);
        Ok(())
    }
    fn start_capture(&mut self, app: &Shared, side: String, name: String) {
        let edge = self.edge;
        let stop = Arc::new(AtomicBool::new(false));
        self.capturing = Some(stop.clone());
        let (tx, rx) = bounded(256);
        self.events = Some(rx);
        self.pending_input = None;
        let app = app.clone();
        self.worker = Some(thread::spawn(move || {
            let capture = if edge {
                input::capture_edge
            } else {
                input::capture
            };
            if let Err(e) = capture(tx, stop.clone(), &name, &side) {
                app.lock().unwrap().note(e.to_string());
            }
            stop.store(true, Ordering::Release);
        }));
    }
    fn rearm(&mut self, app: &Shared, _w: &Wire, id: u32) -> Result<()> {
        if self.edge && self.id == Some(id) && self.events.is_some() && !self.between {
            self.between = true;
            self.events = None;
            self.pending_input = None;
            if let Some(stop) = self.capturing.take() {
                stop.store(true, Ordering::Release);
            }
            app.lock().unwrap().sharing.as_mut().unwrap().phase = "armed";
        }
        Ok(())
    }
    fn event(&mut self, app: &Shared, w: &Wire, id: u32, event: InputEvent) -> Result<()> {
        if self.id != Some(id) {
            return Ok(());
        }
        if self.lease.active(id) && !self.unattended_allowed() {
            return self.revoke_unattended(app, w, "当前不能安全共享，已关闭临时无人值守");
        }
        if self.sender.is_some()
            && !features::desktop_input_allowed(&app.lock().unwrap(), &event)
        {
            return Ok(());
        }
        if let Some(injector) = &mut self.injector {
            if self.between {
                if !matches!(event, InputEvent::Begin) {
                    return Ok(());
                }
                self.between = false;
                app.lock().unwrap().sharing.as_mut().unwrap().phase = "receiving";
            }
            match injector.apply(event) {
                Ok(true) => {}
                Ok(false) if self.edge && injector.crossed_back() => {
                    let mut m = app.lock().unwrap();
                    let k = m.sharing.as_mut().unwrap();
                    // Drop the old injector now to release every held key.
                    self.injector = Some(input::Injector::new(k.side.trim_start_matches("edge-")));
                    self.between = true;
                    drop(m);
                    w.send(Msg::Return(id))?;
                }
                other => {
                    self.stop(app, w, id, true)?;
                    if let Err(e) = other {
                        app.lock().unwrap().note(e.to_string());
                    }
                }
            }
        }
        Ok(())
    }
    fn send_local_event(&mut self, app: &Shared, w: &Wire, event: InputEvent) -> Result<()> {
        if let Some(id) = self.id {
            let event = if self.edge {
                if let Some(rx) = &self.events {
                    input::take_motion_batch(event,rx,&mut self.pending_input)
                } else { event }
            } else { event };
            if matches!(event, InputEvent::Begin) {
                if let Some(sharing) = app.lock().unwrap().sharing.as_mut() { sharing.phase = "sending"; }
            }
            w.send(Msg::Event(id, event))?;
        }
        Ok(())
    }
    fn poll(&mut self, app: &Shared, w: &Wire) -> Result<()> {
        if self.lease.armed() {
            if !self.unattended_allowed() {
                self.revoke_unattended(app, w, "授权已过期或本机停止共享，已关闭临时无人值守")?;
            } else {
                app.lock().unwrap().unattended_seconds = self.lease.remaining(Instant::now());
            }
        }
        let Some(id) = self.id else { return Ok(()) };
        if !self.lease.armed() {
            self.audio.poll(app, w, id)?;
        }
        #[cfg(all(windows, target_env = "msvc"))]
        self.h264.poll(app, w, id, self.sender.as_ref())?;
        if let Some(problem) = self.sender.as_ref().and_then(|s| s.failure()) {
            self.stop(app, w, id, true)?;
            app.lock().unwrap().note(problem);
            return Ok(());
        }
        if self.between && self.worker.as_ref().is_some_and(|w| w.is_finished()) {
            self.worker.take();
            self.between = false;
            let (side, name) = {
                let m = app.lock().unwrap();
                (
                    m.sharing
                        .as_ref()
                        .unwrap()
                        .side
                        .trim_start_matches("edge-")
                        .into(),
                    m.link.peer.clone(),
                )
            };
            self.start_capture(app, side, name);
        }
        if self.deadline.is_some_and(|d| Instant::now() >= d)
            || self.injector.is_some() && input::local_escape()
            || self
                .capturing
                .as_ref()
                .is_some_and(|s| s.load(Ordering::Acquire))
        {
            return self.stop(app, w, id, true);
        }
        for _ in 0..w.input_room() {
            let next = self.pending_input.take()
                .or_else(|| self.events.as_ref().and_then(|rx|rx.try_recv().ok()));
            let Some(event) = next else { break; };
            self.send_local_event(app, w, event)?;
        }
        Ok(())
    }
    fn stop(&mut self, app: &Shared, w: &Wire, id: u32, notify: bool) -> Result<()> {
        if self.id == Some(id) {
            self.reset_preserving_endpoints();
            let mut m = app.lock().unwrap();
            m.unattended_seconds = 0;
            m.link.extra.view = Default::default();
            let screen = m
                .sharing
                .take()
                .is_some_and(|k| matches!(k.side.as_str(), "view" | "phone"));
            m.clear_frame();
            if !notify {
                m.note(if screen {
                    "对方已拒绝或结束远程桌面"
                } else {
                    "对方已拒绝或结束键鼠共享"
                });
            }
            drop(m);
            if notify {
                w.send(Msg::Stop(id))?;
            }
        }
        Ok(())
    }
}
