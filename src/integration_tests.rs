//! Two real Noise peers. Tests use only 127.0.0.1, disposable directories and
//! in-memory commands. Test builds substitute a synthetic screen and no-op inputs.
use crate::{
    model::{Cmd, Config, Model, Shared},
    session::{self, Target},
    wire::Wire,
};
use anyhow::{ensure, Result};
use std::{
    fs,
    net::{TcpListener, TcpStream},
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};

fn wait(app: &Shared, stage: &str, done: impl Fn(&Model) -> bool) -> Result<()> {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        {
            let m = app.lock().unwrap();
            ensure!(
                !m.link.phase.is_empty() && Instant::now() < deadline,
                "{}: waiting for {stage}, phase={}, note={}",
                m.config.name,
                m.link.phase,
                m.note.1
            );
            if done(&m) {
                return Ok(());
            }
        }
        thread::sleep(Duration::from_millis(10));
    }
}

fn cmd(app: &Shared, action: Cmd) -> Result<()> {
    app.lock().unwrap().command(action)
}

fn offer(app: &Shared) -> Result<u32> {
    wait(app, "file offer", |m| m.incoming.is_some())?;
    let m = app.lock().unwrap();
    let job = m.incoming.as_ref().unwrap();
    assert_eq!(job.phase, "wait");
    assert_eq!(job.done, 0);
    Ok(job.id)
}

// Direct dialing normally excludes localhost. Supply our own loopback socket
// here rather than weakening the production address checks for test builds.
fn direct(app: &Shared, socket: TcpStream, dial: bool, dial_password: Option<String>) {
    let request_access = dial_password.is_some();
    direct_with_access(app, socket, dial, dial_password, request_access);
}

fn direct_with_access(app: &Shared, socket: TcpStream, dial: bool, dial_password: Option<String>, request_access: bool) {
    let (tx, rx) = crossbeam_channel::bounded(32);
    let app = app.clone();
    let encrypted = app.lock().unwrap().config.encrypted;
    let cancel = {
        let mut m = app.lock().unwrap();
        m.link.phase = "dial";
        m.link.encrypted = encrypted;
        m.link.sender = Some(tx);
        m.link.cancel.clone()
    };
    thread::spawn(move || {
        let result = Wire::connect(socket, dial, encrypted)
            .and_then(|w| session::run_session(&app, w, rx, dial, dial_password, request_access, &cancel));
        if let Err(e) = result {
            let mut m = app.lock().unwrap();
            m.link.phase = "";
            m.note(format!("{e:#}"));
        }
    });
}

struct Pair {
    a: Shared,
    b: Shared,
    stop_relay: Arc<AtomicBool>,
}

impl Pair {
    fn start(root: &Path, relay: bool) -> Result<Self> {
        Self::modes(root, relay, false, false)
    }
    fn modes(root: &Path, relay: bool, a: bool, b: bool) -> Result<Self> {
        Self::modes_with_rtc(root, relay, a, b, [false, false])
    }
    fn modes_with_rtc(root: &Path, relay: bool, a: bool, b: bool, rtc: [bool; 2]) -> Result<Self> {
        Self::modes_with_opts(root, relay, a, b, rtc, "", None, false)
    }
    fn modes_with_opts(
        root: &Path,
        relay: bool,
        a: bool,
        b: bool,
        rtc: [bool; 2],
        host_password: &str,
        dial_password: Option<&str>,
        wait_ready: bool,
    ) -> Result<Self> {
        let peer = |name: &str| {
            Model::new(Config {
                name: name.to_owned(),
                dir: root.join(name),
                visible: true,
                side: crate::model::default_side(),
                encrypted: if name == "Alpha" { a } else { b },
                password: if name == "Beta" {
                    host_password.to_owned()
                } else {
                    String::new()
                },
            })
        };
        let pair = Self {
            a: peer("Alpha"),
            b: peer("Beta"),
            stop_relay: Arc::default(),
        };
        for (app, rtc_on) in [&pair.a, &pair.b].into_iter().zip(rtc) {
            let mut m = app.lock().unwrap();
            if !relay {
                m.rtc_enabled = rtc_on;
                m.link.route = "局域网".into();
            }
        }
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let addr = listener.local_addr()?;
        if relay {
            let secret = linkloom_relay::generate_secret()?;
            let key = secret.clone();
            let stop = pair.stop_relay.clone();
            thread::spawn(move || linkloom_relay::serve(listener, &key, &stop));
            for (app, dial) in [(&pair.a, true), (&pair.b, false)] {
                session::connect_with_access(
                    app,
                    Target::Relay {
                        server: addr.to_string(),
                        secret: secret.clone(),
                        dial,
                    },
                    false,
                )?;
            }
        } else {
            let client = TcpStream::connect_timeout(&addr, Duration::from_secs(2))?;
            let (server, _) = listener.accept()?;
            server.set_nonblocking(true)?;
            direct(&pair.a, client, true, dial_password.map(str::to_owned));
            direct(&pair.b, server, false, None);
        }
        if wait_ready {
            for app in [&pair.a, &pair.b] {
                wait(app, "password direct ready", |m| m.link.phase == "ready")?;
            }
        } else if dial_password.is_none() {
            for (app, other) in [(&pair.a, "Beta"), (&pair.b, "Alpha")] {
                wait(app, "Noise verification", |m| m.link.phase == "verify")?;
                let m = app.lock().unwrap();
                assert_eq!(m.link.peer, other);
                assert!(!m.link.code.is_empty());
                if relay {
                    assert_eq!(m.link.route, "中继");
                    assert!(m.link.encrypted);
                }
            }
            let code = pair.a.lock().unwrap().link.code.clone();
            assert_eq!(code, pair.b.lock().unwrap().link.code);
        }
        Ok(pair)
    }

    fn confirm(&self) -> Result<()> {
        cmd(&self.a, Cmd::Confirm)?;
        cmd(&self.b, Cmd::Confirm)?;
        for app in [&self.a, &self.b] {
            wait(app, "both confirmations", |m| m.link.phase == "ready")?;
        }
        Ok(())
    }

    fn completed(&self, count: usize) -> Result<()> {
        for app in [&self.a, &self.b] {
            wait(app, "saved acknowledgments", |m| m.history.len() == count)?;
            let m = app.lock().unwrap();
            assert!(m.incoming.is_none() && m.outgoing.is_none());
            assert!(m.queue.is_empty());
            for job in &m.history {
                assert_eq!(job.result, "完成");
            }
        }
        Ok(())
    }
}

#[test]
fn password_direct_grants_full_access_and_rejects_wrong_password() -> Result<()> {
    use crate::features::Action;
    let tmp = tempfile::tempdir()?;

    // 1. Wrong password is rejected cleanly and never enters verify or ready.
    {
        let root = tmp.path().join("wrong");
        fs::create_dir(&root)?;
        let p = Pair::modes_with_opts(
            &root,
            false,
            true,
            true,
            [false, false],
            "admin",
            Some("wrong"),
            false,
        )?;
        for app in [&p.a, &p.b] {
            wait_disconnected(app, "wrong password rejected")?;
            let m = app.lock().unwrap();
            assert!(!m.link.trusted);
            assert!(m.note.1.contains("密码错误"), "unexpected note: {}", m.note.1);
        }
    }

    // 2. Empty host password disables password direct and rejects "admin".
    {
        let root = tmp.path().join("empty-host");
        fs::create_dir(&root)?;
        let p = Pair::modes_with_opts(
            &root,
            false,
            true,
            true,
            [false, false],
            "",
            Some("admin"),
            false,
        )?;
        for app in [&p.a, &p.b] {
            wait_disconnected(app, "empty host password rejected")?;
            let m = app.lock().unwrap();
            assert!(!m.link.trusted);
            assert!(m.note.1.contains("密码错误"), "unexpected note: {}", m.note.1);
        }
    }

    // 3. A configured password connects directly to ready with full access on both sides.
    {
        let root = tmp.path().join("admin");
        fs::create_dir(&root)?;
        let p = Pair::modes_with_opts(
            &root,
            false,
            true,
            true,
            [false, false],
            "local-test-password",
            Some("local-test-password"),
            true,
        )?;
        for app in [&p.a, &p.b] {
            assert!(app.lock().unwrap().link.trusted);
            wait(app, "caps negotiated", |m| m.link.extra.caps.desktop && m.link.extra.caps.viewer)?;
        }

        // Remote desktop auto-approves without Cmd::Permit.
        cmd(&p.a, Cmd::Request("view".into()))?;
        wait(&p.a, "auto-approved view frame", |m| m.frame.is_some())?;
        let view_id = p.a.lock().unwrap().sharing.as_ref().unwrap().id;

        // Multi-monitor switch auto-approves without Cmd::Permit.
        cmd(&p.a, Cmd::Extra(Action::Switch(view_id, 1)))?;
        wait(&p.a, "auto-approved display switch", |m| {
            m.sharing.as_ref().is_some_and(|s| s.id != view_id && s.phase == "sending")
                && m.link.extra.view.current == 1
                && m.frame.is_some()
        })?;
        let switched_id = p.a.lock().unwrap().sharing.as_ref().unwrap().id;

        // Emergency Stop still terminates sharing immediately.
        cmd(&p.b, Cmd::Stop(switched_id))?;
        for app in [&p.a, &p.b] {
            wait(app, "sharing stopped", |m| m.sharing.is_none() && m.frame.is_none())?;
        }

        // Edge KVM auto-approves without Cmd::Permit.
        cmd(&p.a, Cmd::Request("edge-right".into()))?;
        wait(&p.b, "edge auto-approved", |m| {
            m.sharing.as_ref().is_some_and(|s| s.side == "edge-right" && s.phase == "receiving")
        })?;
        let edge_id = p.b.lock().unwrap().sharing.as_ref().unwrap().id;
        cmd(&p.b, Cmd::Stop(edge_id))?;
        for app in [&p.a, &p.b] {
            wait(app, "edge stopped", |m| m.sharing.is_none())?;
        }

        // File transfer auto-accepts without Cmd::Reply.
        let sample = vec![42u8; 64 * 1024 + 9];
        let file = root.join("auto-sample.bin");
        fs::write(&file, &sample)?;
        p.a.lock().unwrap().stage(vec![file])?;
        cmd(&p.a, Cmd::Send)?;
        p.completed(1)?;
        assert_eq!(fs::read(root.join("Beta/auto-sample.bin"))?, sample);

        // One-sided clipboard toggle auto-enables both sides and syncs text.
        cmd(&p.a, Cmd::Clip(true))?;
        for app in [&p.a, &p.b] {
            wait(app, "clipboard auto-enabled", |m| m.clip.enabled)?;
        }
        let epoch = p.a.lock().unwrap().clip_epoch;
        cmd(
            &p.a,
            Cmd::Copied(epoch, crate::clipboard::Content::Text("一键同步".into())),
        )?;
        wait(&p.b, "clipboard text delivered", |m| {
            m.note.1 == "模拟剪贴板: 一键同步"
        })?;
    }
    Ok(())
}

#[test]
fn direct_one_approval_allows_files_remote_and_clipboard_until_disconnect() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let peer = |name: &str, encrypted| Model::new(Config {
        name: name.into(), dir: tmp.path().join(name), visible: true, encrypted,
        side: crate::model::default_side(), password: String::new(),
    });
    let pair = Pair {
        a: peer("Alpha", true),
        // Even with false in memory, production incoming connections always use encryption.
        b: peer("Beta", false),
        stop_relay: Arc::default(),
    };
    for approve in [false, true] {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let socket = TcpStream::connect(listener.local_addr()?)?;
        session::connect(&pair.b, Target::Incoming(listener.accept()?.0))?;
        let link = crate::model::Link::default();
        pair.a.lock().unwrap().link = link;
        direct_with_access(&pair.a, socket, true, None, true);
        wait(&pair.a, "waiting for approval", |m| m.link.phase == "awaitApproval")?;
        wait(&pair.b, "incoming approval", |m| m.link.phase == "approve")?;
        for app in [&pair.a, &pair.b] {
            let m = app.lock().unwrap();
            assert!(m.link.encrypted && !m.link.trusted);
            assert!(m.sharing.is_none() && !m.clip.enabled);
        }
        if !approve {
            pair.b.lock().unwrap().link.cancel.store(true, Ordering::Release);
            wait_disconnected(&pair.b, "one approval declined")?;
            wait_disconnected(&pair.a, "request was rejected")?;
        }
    }
    cmd(&pair.b, Cmd::Confirm)?;
    for app in [&pair.a, &pair.b] {
        wait(app, "one approval accepted", |m| m.link.phase == "ready" && m.link.trusted
            && m.link.extra.caps.desktop)?;
    }
    let file = tmp.path().join("one-approval.txt");
    fs::write(&file, b"ok")?;
    pair.a.lock().unwrap().stage(vec![file])?;
    cmd(&pair.a, Cmd::Send)?;
    pair.completed(1)?;
    for app in [&pair.a, &pair.b] {
        wait(app, "negotiated round-trip measurement", |m| m.link.round_trip_ms.is_some())?;
    }
    assert_eq!(fs::read(tmp.path().join("Beta/one-approval.txt"))?, b"ok");
    let parked = tmp.path().join("parked.txt");
    let dropped = tmp.path().join("dropped.txt");
    fs::write(&parked, b"not selected for the drop")?;
    fs::write(&dropped, b"explicit drop")?;
    pair.a.lock().unwrap().stage(vec![parked.clone()])?;
    cmd(&pair.a, Cmd::SendDrop(vec![dropped]))?;
    wait(&pair.a, "drop finished", |m| m.history.len() == 2 && m.outgoing.is_none())?;
    wait(&pair.b, "drop received", |m| m.history.len() == 2 && m.incoming.is_none())?;
    assert_eq!(pair.a.lock().unwrap().paths, vec![parked]);
    assert_eq!(fs::read(tmp.path().join("Beta/dropped.txt"))?, b"explicit drop");
    assert!(!tmp.path().join("Beta/parked.txt").exists());
    cmd(&pair.a, Cmd::Request("view".into()))?;
    wait(&pair.a, "remote desktop without another approval", |m| m.frame.is_some())?;
    for app in [&pair.a, &pair.b] {
        wait(app, "clipboard enabled by default after one approval", |m| m.clip.enabled)?;
    }
    cmd(&pair.b, Cmd::Clip(false))?;
    wait(&pair.a, "remote clipboard off", |m| !m.clip.remote)?;
    cmd(&pair.a, Cmd::Clip(true))?;
    cmd(&pair.a, Cmd::Extra(crate::features::Action::Chat("after-clip-request".into())))?;
    wait(&pair.b, "clipboard did not reopen after local opt-out", |m| {
        m.link.extra.messages.back().is_some_and(|l| l.text == "after-clip-request")
    })?;
    assert!(!pair.b.lock().unwrap().clip.enabled);
    pair.b.lock().unwrap().link.cancel.store(true, Ordering::Release);
    wait_disconnected(&pair.b, "session ended")?;
    assert!(!pair.b.lock().unwrap().link.trusted);
    Ok(())
}

#[test]
fn rtc_needs_two_opt_ins_and_preserves_file_and_screen_permissions() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    for peer_opted_in in [false, true] {
        let root = tmp.path().join(if peer_opted_in { "rtc" } else { "tcp" });
        fs::create_dir(&root)?;
        let p = Pair::modes_with_rtc(&root, false, true, true, [true, peer_opted_in])?;
        cmd(&p.a, Cmd::Confirm)?;
        wait(&p.a, "local confirmation without remote proof", |m| m.link.confirmed)?;
        assert_eq!(p.a.lock().unwrap().link.phase, "verify");
        cmd(&p.b, Cmd::Confirm)?;
        for app in [&p.a, &p.b] {
            let route = if peer_opted_in { "WebRTC 直连" } else { "局域网" };
            wait(app, route, |m| m.link.phase == "ready" && m.link.route == route)?;
        }

        let sample = vec![91u8; 192 * 1024 + 17];
        let file = root.join("wire-sample.bin");
        fs::write(&file, &sample)?;
        p.a.lock().unwrap().stage(vec![file])?;
        cmd(&p.a, Cmd::Send)?;
        let id = offer(&p.b)?;
        assert!(!root.join("Beta/wire-sample.bin").exists());
        cmd(&p.b, Cmd::Reply(id, true))?;
        p.completed(1)?;
        assert_eq!(fs::read(root.join("Beta/wire-sample.bin"))?, sample);

        cmd(&p.a, Cmd::Request("view".into()))?;
        wait(&p.b, "screen still needs its own permission", |m| {
            m.sharing.as_ref().is_some_and(|s| s.phase == "offer")
        })?;
        assert!(p.a.lock().unwrap().frame.is_none());
        let id = p.b.lock().unwrap().sharing.as_ref().unwrap().id;
        cmd(&p.b, Cmd::Permit(id, true))?;
        wait(&p.a, "approved screen across the chosen path", |m| m.frame.is_some())?;
        cmd(&p.b, Cmd::Stop(id))?;
        wait(&p.a, "screen stopped", |m| m.sharing.is_none() && m.frame.is_none())?;
    }
    Ok(())
}

impl Drop for Pair {
    fn drop(&mut self) {
        self.stop_relay.store(true, Ordering::Relaxed);
        for app in [&self.a, &self.b] {
            if let Ok(m) = app.lock() {
                m.link.cancel.store(true, Ordering::Relaxed);
            }
        }
    }
}

#[test]
fn temporary_unattended_is_encrypted_scoped_and_revocable() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    for encrypted in [false, true] {
        let pair = Pair::modes(tmp.path(), false, encrypted, encrypted)?;
        cmd(&pair.b, Cmd::Unattended(true))?;
        pair.confirm()?;
        assert_eq!(pair.b.lock().unwrap().unattended_seconds, 0);
        cmd(&pair.b, Cmd::Unattended(true))?;
        if !encrypted {
            wait(&pair.b, "clear-file connection was denied", |m| {
                m.note.1.contains("仅可在已核验的加密连接中")
            })?;
            assert_eq!(pair.b.lock().unwrap().unattended_seconds, 0);
            continue;
        }
        wait(&pair.b, "host opted in", |m| m.unattended_seconds > 0)?;
        assert_eq!(pair.a.lock().unwrap().unattended_seconds, 0);
        cmd(&pair.a, Cmd::Request("edge-left".into()))?;
        wait(&pair.b, "keyboard still needs specific consent", |m| {
            m.sharing.as_ref().is_some_and(|s| s.phase == "offer")
        })?;
        cmd(&pair.b, Cmd::Stop(0))?;
        for app in [&pair.a, &pair.b] {
            wait(app, "no active sharing", |m| m.sharing.is_none())?;
        }
        assert_eq!(pair.b.lock().unwrap().unattended_seconds, 0);
        cmd(&pair.b, Cmd::Unattended(true))?;
        wait(&pair.b, "host opted in again", |m| m.unattended_seconds > 0)?;
        cmd(&pair.a, Cmd::Request("view".into()))?;
        wait(&pair.a, "approved synthetic frame", |m| m.frame.is_some())?;
        assert_eq!(
            pair.b.lock().unwrap().sharing.as_ref().unwrap().phase,
            "receiving"
        );
        cmd(&pair.b, Cmd::Unattended(false))?;
        for app in [&pair.a, &pair.b] {
            wait(app, "explicit revocation ended sharing", |m| {
                m.sharing.is_none() && m.frame.is_none() && m.unattended_seconds == 0
            })?;
        }
        cmd(&pair.a, Cmd::Request("view".into()))?;
        wait(&pair.b, "new view requires new consent", |m| {
            m.sharing.as_ref().is_some_and(|s| s.phase == "offer")
        })?;
        assert!(pair.a.lock().unwrap().frame.is_none());
        cmd(&pair.b, Cmd::Stop(0))?;
        for app in [&pair.a, &pair.b] {
            wait(app, "request was stopped", |m| m.sharing.is_none())?;
        }
        cmd(&pair.b, Cmd::Unattended(true))?;
        wait(&pair.b, "host opted in for a third time", |m| {
            m.unattended_seconds > 0
        })?;
        pair.b
            .lock()
            .unwrap()
            .link
            .cancel
            .store(true, Ordering::Release);
        wait(&pair.b, "disconnect removed the lease", |m| {
            m.unattended_seconds == 0
        })?;
    }
    Ok(())
}

#[test]
fn device_id_is_local_stable_and_validated() -> Result<()> {
    use crate::model::{load_device_id, valid_id};
    let tmp = tempfile::tempdir()?;
    let id = load_device_id(tmp.path())?;
    assert!(valid_id(&id));
    assert_eq!(load_device_id(tmp.path())?, id);
    for v in [
        "",
        "10000000",
        "000000000",
        "1234567890",
        "100 00223",
        "test",
    ] {
        assert!(!valid_id(v));
    }
    fs::write(tmp.path().join("device-id"), "not an id")?;
    assert!(valid_id(&load_device_id(tmp.path())?));
    Ok(())
}

#[test]
fn one_time_invite_gate_precedes_verification() -> Result<()> {
    for correct in [false, true] {
        let tmp = tempfile::tempdir()?;
        let make = |name: &str, id: &str| {
            let m = Model::new(Config {
                name: name.to_owned(),
                dir: tmp.path().join(name),
                visible: true,
                side: crate::model::default_side(),
                encrypted: false,
                password: String::new(),
            });
            m.lock().unwrap().device_id = id.into();
            m
        };
        let pair = Pair {
            a: make("Desk", "123456789"),
            b: make("Phone", "987654321"),
            stop_relay: Arc::default(),
        };
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let server = listener.local_addr()?.to_string();
        let secret = linkloom_relay::generate_secret()?;
        let key = secret.clone();
        let stop = pair.stop_relay.clone();
        thread::spawn(move || linkloom_relay::serve(listener, &key, &stop));
        let invite = |dial, room: &str, pin: &str| Target::Invite {
            server: server.clone(),
            secret: secret.clone(),
            dial,
            room: room.into(),
            pin: pin.into(),
        };
        assert!(session::connect(&pair.a, invite(true, "123456789", "12345678")).is_err());
        assert!(session::connect(&pair.a, invite(true, "987654321", "no-code")).is_err());
        session::connect(&pair.b, invite(false, "", ""))?;
        let (room, mut pin) = {
            let m = pair.b.lock().unwrap();
            assert_eq!(m.link.phase, "dial");
            assert!(m.link.encrypted);
            assert_eq!(m.link.invite.len(), 8);
            assert_eq!(m.link.room, m.device_id);
            (m.link.room.clone(), m.link.invite.clone())
        };
        if !correct {
            pin.replace_range(..1, "0");
        }
        session::connect(&pair.a, invite(true, &room, &pin))?;
        assert!(pair.a.lock().unwrap().link.invite.is_empty());
        if correct {
            for (app, phase) in [(&pair.a, "awaitApproval"), (&pair.b, "approve")] {
                wait(app, "password accepted before human confirmation", |m| {
                    m.link.phase == phase
                })?;
                let m = app.lock().unwrap();
                assert!(m.link.invite.is_empty() && m.link.encrypted && !m.link.confirmed);
                assert!(m.sharing.is_none() && !m.clip.enabled);
                let public = serde_json::to_string(&*m)?;
                assert!(
                    !public.contains(&secret) && !public.contains(&format!("\"invite\":\"{pin}\""))
                );
            }
            cmd(&pair.b, Cmd::Confirm)?;
            for app in [&pair.a, &pair.b] {
                wait(app, "single approval grants session access", |m| {
                    m.link.phase == "ready" && m.link.trusted
                })?;
            }
        } else {
            let end = Instant::now() + Duration::from_secs(10);
            for app in [&pair.a, &pair.b] {
                loop {
                    {
                        let m = app.lock().unwrap();
                        assert_ne!(m.link.phase, "verify");
                        assert_ne!(m.link.phase, "ready");
                        if m.link.phase.is_empty() {
                            assert!(m.link.invite.is_empty() && m.sharing.is_none());
                            assert!(!m.last_error.is_empty() && !m.last_error.contains(&pin));
                            break;
                        }
                    }
                    ensure!(Instant::now() < end, "unsuccessful invite must disconnect");
                    thread::sleep(Duration::from_millis(15));
                }
            }
        }
    }
    Ok(())
}

#[test]
fn simultaneous_multifile_transfers_preserve_existing_files() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let pair = Pair::start(root, false)?;
    pair.confirm()?;
    let a = vec![0xA5; 8 * 1024 * 1024 + 13];
    let b = vec![0x5A; 6 * 1024 * 1024 + 1];
    fs::write(root.join("空.txt"), [])?;
    fs::write(root.join("照片.bin"), &a)?;
    fs::write(root.join("反向.bin"), &b)?;
    fs::create_dir(root.join("Beta"))?;
    fs::write(root.join("Beta/照片.bin"), b"original")?;
    pair.a
        .lock()
        .unwrap()
        .stage(vec![root.join("空.txt"), root.join("照片.bin")])?;
    pair.b.lock().unwrap().stage(vec![root.join("反向.bin")])?;
    cmd(&pair.a, Cmd::Send)?;
    cmd(&pair.b, Cmd::Send)?;
    let to_a = offer(&pair.a)?;
    let to_b = offer(&pair.b)?;
    assert_ne!(to_a, to_b);
    cmd(&pair.a, Cmd::Reply(to_a, true))?;
    cmd(&pair.b, Cmd::Reply(to_b, true))?;
    pair.completed(2)?;
    assert_eq!(fs::read(root.join("Alpha/反向.bin"))?, b);
    assert_eq!(fs::metadata(root.join("Beta/空.txt"))?.len(), 0);
    assert_eq!(fs::read(root.join("Beta/照片.bin"))?, b"original");
    assert_eq!(fs::read(root.join("Beta/照片 (1).bin"))?, a);
    assert_eq!(fs::read_dir(root.join("Beta"))?.count(), 3);
    let m = pair.b.lock().unwrap();
    let received = m.history.iter().find(|job| !job.sent).unwrap();
    assert_eq!(received.items[1].name, "照片 (1).bin");
    assert_eq!(received.total, a.len() as u64);
    Ok(())
}

#[test]
fn require_dual_consent_and_honor_file_and_control_refusals() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let pair = Pair::start(tmp.path(), false)?;
    let path = tmp.path().join("private.txt");
    fs::write(&path, b"private")?;
    pair.a.lock().unwrap().stage(vec![path])?;

    // FIFO commands: seeing confirmed proves the two premature commands ran.
    cmd(&pair.a, Cmd::Send)?;
    cmd(&pair.a, Cmd::Request("left".into()))?;
    cmd(&pair.a, Cmd::Confirm)?;
    wait(&pair.a, "local confirmation", |m| m.link.confirmed)?;
    for app in [&pair.a, &pair.b] {
        let m = app.lock().unwrap();
        assert_eq!(m.link.phase, "verify");
        assert!(m.outgoing.is_none() && m.incoming.is_none() && m.sharing.is_none());
    }
    cmd(&pair.b, Cmd::Confirm)?;
    for app in [&pair.a, &pair.b] {
        wait(app, "peer confirmation", |m| m.link.phase == "ready")?;
    }
    cmd(&pair.a, Cmd::Send)?;
    let id = offer(&pair.b)?;
    cmd(&pair.b, Cmd::Reply(id, false))?;
    for app in [&pair.a, &pair.b] {
        wait(app, "refused offer", |m| !m.history.is_empty())?;
        let m = app.lock().unwrap();
        assert_ne!(m.history[0].result, "完成");
        assert!(m.outgoing.is_none() && m.incoming.is_none());
    }
    assert!(!tmp.path().join("Beta").exists());
    cmd(&pair.a, Cmd::Request("right".into()))?;
    wait(&pair.b, "control offer", |m| m.sharing.is_some())?;
    let id = {
        let m = pair.b.lock().unwrap();
        let control = m.sharing.as_ref().unwrap();
        assert_eq!(control.phase, "offer");
        assert_eq!(control.side, "right");
        control.id
    };
    cmd(&pair.b, Cmd::Permit(id, false))?;
    for app in [&pair.a, &pair.b] {
        wait(app, "declined control", |m| m.sharing.is_none())?;
    }
    Ok(())
}

#[test]
fn remote_desktop_requires_its_own_consent_and_clears_on_stop() -> Result<()> {
    use crate::input::InputEvent;
    for relay in [false, true] {
        let tmp = tempfile::tempdir()?;
        let pair = Pair::start(tmp.path(), relay)?;
        pair.confirm()?;
        let (posted, frames) = crossbeam_channel::bounded(1);
        let wake = Arc::new(crate::video::FrameWake::new(move || {
            let _ = posted.try_send(());
        }));
        pair.a.lock().unwrap().frame_wake = Some(wake.clone());
        let ask = || -> Result<u32> {
            cmd(&pair.a, Cmd::Request("view".into()))?;
            wait(&pair.b, "explicit screen offer", |m| {
                m.sharing
                    .as_ref()
                    .is_some_and(|s| s.phase == "offer" && s.side == "view")
            })?;
            let m = pair.b.lock().unwrap();
            assert!(m.frame.is_none());
            Ok(m.sharing.as_ref().unwrap().id)
        };
        let denied = ask()?;
        cmd(&pair.b, Cmd::Permit(denied, false))?;
        for app in [&pair.a, &pair.b] {
            wait(app, "screen declined", |m| m.sharing.is_none())?;
            assert!(app.lock().unwrap().frame.is_none());
        }
        let id = ask()?;
        assert_ne!(denied, id);
        // Stale permission for a prior request must not start this one.
        cmd(&pair.b, Cmd::Permit(denied, true))?;
        cmd(&pair.b, Cmd::Clip(true))?;
        wait(&pair.a, "command barrier", |m| m.clip.remote)?;
        {
            let m = pair.a.lock().unwrap();
            assert_eq!(m.sharing.as_ref().unwrap().phase, "asking");
            assert!(m.frame.is_none());
        }
        assert!(frames.is_empty());
        cmd(&pair.b, Cmd::Permit(id, true))?;
        frames.recv_timeout(Duration::from_secs(5))?;
        wake.ready();
        {
            let mut m = pair.a.lock().unwrap();
            let f = m.frame.take().unwrap();
            assert_eq!(m.sharing.as_ref().unwrap().phase, "sending");
            assert_eq!((f.x, f.y), (123, 456));
            assert!(f.jpeg.starts_with(&[255, 216, 255]));
        }
        cmd(
            &pair.a,
            Cmd::ViewInput(id, InputEvent::Point { x: 11, y: 22 }),
        )?;
        cmd(&pair.a, Cmd::ViewInput(id, InputEvent::Release))?;
        frames.recv_timeout(Duration::from_secs(5))?;
        assert!(pair.a.lock().unwrap().frame.is_some());
        let stopper = if relay { &pair.a } else { &pair.b };
        cmd(stopper, Cmd::Stop(id))?;
        for app in [&pair.a, &pair.b] {
            wait(app, "sharing ended", |m| m.sharing.is_none())?;
            let m = app.lock().unwrap();
            assert!(m.frame.is_none());
            assert_eq!(m.link.phase, "ready");
        }
    }
    Ok(())
}

#[test]
fn encrypted_file_transfer_over_local_relay() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let pair = Pair::start(tmp.path(), true)?;
    pair.confirm()?;
    let path = tmp.path().join("relay.bin");
    let payload: Vec<u8> = (0..160_013).map(|i| (i % 251) as u8).collect();
    fs::write(&path, &payload)?;
    pair.b.lock().unwrap().stage(vec![path])?;
    cmd(&pair.b, Cmd::Send)?;
    cmd(&pair.a, Cmd::Reply(offer(&pair.a)?, true))?;
    pair.completed(1)?;
    assert_eq!(fs::read(tmp.path().join("Alpha/relay.bin"))?, payload);
    Ok(())
}

// Run the actual Android session state machine against the Windows session
// over an encrypted loopback wire. No JNI, screen APIs or OS input in tests.
#[test]
fn android_and_windows_can_reverse_direction_without_reusing_consent() -> Result<()> {
    mobile_round_trip(false, false)?;
    mobile_round_trip(true, false)?;
    mobile_round_trip(true, true)
}

fn mobile_round_trip(upgraded: bool, frame_rate: bool) -> Result<()> {
    use crate::{
        features::Action,
        input::InputEvent,
        mobile_kvm::Kvm,
        video::FrameRate,
        wire::{Gesture, Msg},
    };
    let tmp = tempfile::tempdir()?;
    let make = |name: &str| {
        Model::new(Config {
            name: name.to_owned(),
            dir: tmp.path().join(name),
            visible: true,
            side: "right".into(),
            encrypted: false,
            password: String::new(),
        })
    };
    let pc = make("Desk");
    let phone = make("Pocket");
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let socket = TcpStream::connect(listener.local_addr()?)?;
    direct(&pc, listener.accept()?.0, false, None);
    let wire = Wire::connect(socket, true, false)?;
    let next = || -> Result<Msg> {
        loop {
            let msg = wire.rx.recv_timeout(Duration::from_secs(3))?;
            match msg {
                Msg::Ping => {}
                Msg::LatencyProbe(seq) => wire.send(Msg::LatencyEcho(seq))?,
                msg => return Ok(msg),
            }
        }
    };
    wire.send(Msg::Hello("Pocket".into(), false, true))?;
    assert!(matches!(next()?, Msg::Hello(_, false, false)));
    wait(&pc, "phone verification", |m| {
        m.link.phase == "verify" && m.link.mobile
    })?;
    cmd(&pc, Cmd::Confirm)?;
    assert!(matches!(next()?, Msg::Confirm));
    wire.send(Msg::Confirm)?;
    wait(&pc, "phone confirmed", |m| m.link.phase == "ready")?;
    // A v0.6 phone ignores the reserved stale receipt. It must not get
    // Capabilities or any other new variant without probing back.
    assert!(matches!(next()?, Msg::Saved(0)));
    if upgraded {
        wire.send(Msg::Saved(0))?;
        let Msg::Capabilities(mut host_caps) = next()? else { anyhow::bail!("missing host capabilities") };
        assert!(host_caps.desktop && host_caps.quick_video && host_caps.frame_pulse && host_caps.frame_rate);
        host_caps.frame_rate &= frame_rate;
        phone.lock().unwrap().link.extra.caps = host_caps;
        let mut caps = crate::features::Capabilities::local(false);
        caps.desktop = false;
        caps.frame_rate = frame_rate;
        wire.send(Msg::Capabilities(caps))?;
        wait(&pc, "new phone video negotiation", |m| {
            m.link.quick_video() && m.link.extra.caps.frame_pulse
                && m.link.extra.caps.frame_rate == frame_rate && !m.link.extra.caps.desktop
        })?;
    }
    phone.lock().unwrap().link.phase = "ready";
    let mut mobile = Kvm::default();
    mobile.request(&phone, &wire, 1, "view".into(), None)?;
    wait(&pc, "phone requesting screen", |m| {
        m.sharing
            .as_ref()
            .is_some_and(|s| s.side == "view" && s.phase == "offer")
    })?;
    cmd(&pc, Cmd::Permit(1, true))?;
    assert!(matches!(next()?, Msg::Allow(1)));
    mobile.begin(&phone, &wire, 1)?;
    assert!(mobile.viewing);
    let frame = loop {
        let msg = next()?;
        if matches!(msg, Msg::Displays(1, ..)) {
            assert!(upgraded);
            continue;
        }
        if let Some(frame) = mobile.decoder.push(msg)? {
            break frame;
        }
    };
    assert_eq!((frame.x, frame.y), (123, 456));
    if upgraded {
        assert!(matches!(next()?, Msg::FramePulse { id: 1, x: 123, y: 456, .. }));
    }
    if frame_rate {
        crate::features::command(&phone, &wire, 3, Action::FrameRate(1, FrameRate::try_from("15".to_owned()).unwrap()))?;
        wait(&pc, "phone selects Windows frame rate", |m| m.link.extra.view.frame_rate == FrameRate::try_from("15".to_owned()).unwrap())?;
    }
    wire.send(Msg::Event(1, InputEvent::Point { x: 42, y: 74 }))?;
    wire.send(Msg::Event(1, InputEvent::Release))?;
    mobile.stop(&phone, &wire, 1, true)?;
    wait(&pc, "phone ended control", |m| m.sharing.is_none())?;
    assert!(!mobile.viewing);
    // The same pairing, with a fresh Windows-initiated offer each time.
    for control in [false, true] {
        cmd(&pc, Cmd::Request("phone".into()))?;
        let id = loop {
            match next()? {
                Msg::Control(id, side) if side == "phone" => break id,
                Msg::Picture { id: 1, .. } | Msg::FramePulse { id: 1, .. } => continue,
                msg => anyhow::bail!("unexpected mobile request {msg:?}"),
            }
        };
        mobile.incoming(&phone, &wire, id, "phone".into())?;
        mobile.set_frame_rate(&phone, id, FrameRate::try_from("10".to_owned()).unwrap());
        assert_eq!(phone.lock().unwrap().link.extra.view.frame_rate, FrameRate::AUTO);
        let g = Gesture {
            x: 11000,
            y: 43000,
            to_x: 11000,
            to_y: 20000,
            ms: 240,
        };
        mobile.touch(&phone, id, g);
        assert!(phone.lock().unwrap().gesture.is_none());
        mobile.permit(&phone, &wire, id + 2, true, true)?;
        assert_eq!(
            phone.lock().unwrap().sharing.as_ref().unwrap().phase,
            "offer"
        );
        mobile.permit(&phone, &wire, id, true, control)?;
        phone.lock().unwrap().frame = Some(crate::screen::capture()?);
        mobile.poll(&phone, &wire)?;
        wait(&pc, "phone screen", |m| {
            m.frame.is_some()
                && m.sharing.as_ref().is_some_and(|s| {
                    s.phase == "sending" && s.side == "phone" && s.touch == control
                })
        })?;
        cmd(&pc, Cmd::Extra(Action::FrameRate(id, FrameRate::try_from("10".to_owned()).unwrap())))?;
        if frame_rate {
            let Msg::FrameRate(received, rate) = next()? else {
                anyhow::bail!("missing phone FPS setting")
            };
            assert_eq!((received, rate), (id, FrameRate::try_from("10".to_owned()).unwrap()));
            mobile.set_frame_rate(&phone, id + 2, rate);
            assert_eq!(phone.lock().unwrap().link.extra.view.frame_rate, FrameRate::AUTO);
            mobile.set_frame_rate(&phone, received, rate);
            assert_eq!(phone.lock().unwrap().link.extra.view.frame_rate, FrameRate::try_from("10".to_owned()).unwrap());
        }
        // An ordinary key packet must never generate a touch.
        mobile.event(&phone, &wire, id, InputEvent::Begin)?;
        assert!(phone.lock().unwrap().gesture.is_none());
        cmd(&pc, Cmd::Touch(id, g))?;
        cmd(&pc, Cmd::Navigate(id, crate::wire::Navigation::Back))?;
        // Stop is a FIFO barrier; view-only sends no gesture to the other peer.
        cmd(&pc, Cmd::Stop(id))?;
        if control {
            let Msg::Touch(n, gesture) = next()? else {
                anyhow::bail!("missing single gesture")
            };
            mobile.touch(&phone, n, gesture);
            let (_, received) = phone.lock().unwrap().gesture.take().unwrap();
            assert!(matches!(received,crate::wire::PhoneInput::Gesture(g) if g.to_y==20000));
            let Msg::Navigate(n, nav) = next()? else {
                anyhow::bail!("missing phone navigation")
            };
            mobile.navigate(&phone, n, nav);
            let (_, received) = phone.lock().unwrap().gesture.take().unwrap();
            assert_eq!(serde_json::to_string(&received)?, r#"{"nav":"back"}"#);
        } else {
            mobile.touch(&phone, id, g);
            mobile.navigate(&phone, id, crate::wire::Navigation::Home);
            assert!(phone.lock().unwrap().gesture.is_none());
        }
        assert!(matches!(next()?,Msg::Stop(n) if n==id));
        mobile.stop(&phone, &wire, id, false)?;
        assert_eq!(phone.lock().unwrap().link.extra.view.frame_rate, FrameRate::AUTO);
        mobile.touch(&phone, id, g);
        assert!(phone.lock().unwrap().gesture.is_none());
        assert!(pc.lock().unwrap().frame.is_none());
    }
    mobile.rearm(&phone, &wire, 0)?;
    pc.lock()
        .unwrap()
        .link
        .cancel
        .store(true, Ordering::Release);
    Ok(())
}

#[test]
fn no_silent_downgrade_and_v1_config_migration() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let cfg: Config = serde_json::from_str(r#"{"name":"Old","dir":"D:/Temp","visible":true}"#)?;
    assert!(cfg.encrypted);
    let cfg: Config = serde_json::from_str(r#"{"name":"Old","dir":"D:/Temp","visible":true,"encrypted":false}"#)?;
    assert!(cfg.encrypted);
    assert_eq!(cfg.side, "right");
    assert!(Pair::modes(tmp.path(), false, true, false).is_err());
    assert!(Pair::modes(tmp.path(), false, false, true).is_err());
    Ok(())
}

#[test]
fn copy_needs_both_then_delivers_to_peer_without_erasing_manual_queue() -> Result<()> {
    use crate::clipboard::Content;
    for encrypted in [false, true] {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path();
        let pair = Pair::modes(root, false, encrypted, encrypted)?;
        pair.confirm()?;
        cmd(&pair.a, Cmd::Clip(true))?;
        wait(&pair.b, "remote opted in", |m| m.clip.remote)?;
        assert!(!pair.b.lock().unwrap().clip.enabled);
        cmd(&pair.b, Cmd::Clip(true))?;
        wait(&pair.a, "consent", |m| m.clip.enabled)?;
        let epoch = pair.a.lock().unwrap().clip_epoch;
        cmd(
            &pair.a,
            Cmd::Copied(epoch, Content::Text("共享文字".into())),
        )?;
        wait(&pair.b, "mock text received", |m| {
            m.note.1 == "模拟剪贴板: 共享文字"
        })?;
        let keep = root.join("手动队列.txt");
        fs::write(&keep, b"not sent")?;
        pair.a.lock().unwrap().stage(vec![keep])?;
        let file = root.join("文件.txt");
        let payload = vec![2u8; 500_001];
        fs::write(&file, &payload)?;
        cmd(&pair.a, Cmd::Copied(epoch, Content::Files(vec![file])))?;
        wait(&pair.b, "file committed", |m| m.last_files.len() == 1)?;
        wait(&pair.a, "acknowledged", |m| !m.history.is_empty())?;
        assert_eq!(pair.a.lock().unwrap().queue[0].name, "手动队列.txt");
        assert_eq!(
            pair.b.lock().unwrap().last_files[0],
            root.join("Beta/文件.txt")
        );
        assert_eq!(fs::read(root.join("Beta/文件.txt"))?, payload);
        assert!(!root.join("Beta/手动队列.txt").exists());
        cmd(&pair.b, Cmd::Clip(false))?;
        wait(&pair.a, "consent revoked", |m| !m.clip.enabled)?;
        cmd(&pair.a, Cmd::Copied(epoch, Content::Text("stale".into())))?;
        cmd(&pair.a, Cmd::Request("edge-bottom-right".into()))?;
        wait(&pair.b, "edge request", |m| m.sharing.is_some())?;
        let sharing = pair.b.lock().unwrap();
        assert!(!sharing.note.1.contains("stale"));
        assert_eq!(sharing.sharing.as_ref().unwrap().side, "edge-bottom-right");
    }
    Ok(())
}

fn wait_disconnected(app: &Shared, stage: &str) -> Result<()> {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        {
            let m = app.lock().unwrap();
            if m.link.phase.is_empty() {
                return Ok(());
            }
            ensure!(
                Instant::now() < deadline,
                "{}: waiting for disconnect ({stage}), phase={}, note={}",
                m.config.name,
                m.link.phase,
                m.note.1
            );
        }
        thread::sleep(Duration::from_millis(10));
    }
}

fn open_raw_host(root: &Path, encrypted: bool, negotiate: bool) -> Result<(Shared, Wire)> {
    open_raw_host_with(
        root,
        encrypted,
        negotiate.then(|| crate::features::Capabilities::local(encrypted)),
    )
}

fn open_raw_host_with(
    root: &Path,
    encrypted: bool,
    peer_caps: Option<crate::features::Capabilities>,
) -> Result<(Shared, Wire)> {
    use crate::wire::Msg;
    let host = Model::new(Config {
        name: "Host".to_owned(),
        dir: root.join("Host"),
        visible: true,
        side: crate::model::default_side(),
        encrypted,
        password: String::new(),
    });
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let socket = TcpStream::connect(listener.local_addr()?)?;
    let (server, _) = listener.accept()?;
    server.set_nonblocking(true)?;
    direct(&host, server, false, None);
    let wire = Wire::connect(socket, true, encrypted)?;
    let next = || -> Result<Msg> {
        loop {
            let msg = wire.rx.recv_timeout(Duration::from_secs(3))?;
            if !matches!(msg, Msg::Ping) {
                return Ok(msg);
            }
        }
    };
    wire.send(Msg::Hello("Peer".into(), encrypted, false))?;
    assert!(matches!(next()?, Msg::Hello(_, mode, false) if mode == encrypted));
    wait(&host, "raw peer verify", |m| m.link.phase == "verify")?;
    cmd(&host, Cmd::Confirm)?;
    assert!(matches!(next()?, Msg::Confirm));
    wire.send(Msg::Confirm)?;
    wait(&host, "raw peer ready", |m| m.link.phase == "ready")?;
    assert!(matches!(next()?, Msg::Saved(0)));
    if let Some(caps) = peer_caps {
        wire.send(Msg::Saved(0))?;
        assert!(matches!(next()?, Msg::Capabilities(c) if c.desktop && c.viewer));
        wire.send(Msg::Capabilities(caps))?;
        wait(&host, "raw peer negotiated", |m| m.link.extra.caps.viewer)?;
    }
    Ok((host, wire))
}

#[test]
fn smart_frames_require_negotiation_and_screen_consent() -> Result<()> {
    use crate::{features::Capabilities, wire::Msg};
    let temp = tempfile::tempdir()?;
    let old_peer: Capabilities = serde_json::from_str(
        r#"{"chat":true,"shelf":true,"desktop":true,"viewer":true}"#,
    )?;
    assert!(!old_peer.frame_pulse);
    let mut modern = Capabilities::local(false);
    modern.latency_probe = false; // the raw fixture tests frame pacing, not round-trip probes
    for caps in [old_peer, modern] {
        // Clear files still use the encrypted control/remote-picture path.
        let (host, wire) = open_raw_host_with(temp.path(), false, Some(caps))?;
        wire.send(Msg::Control(1, "view".into()))?;
        wait(&host, "screen consent prompt", |m| m.sharing.as_ref().is_some_and(|s| s.phase == "offer"))?;
        while let Ok(msg) = wire.rx.recv_timeout(Duration::from_millis(175)) {
            assert!(matches!(msg, Msg::Ping));
        }
        cmd(&host, Cmd::Permit(1, true))?;
        let end = Instant::now() + Duration::from_secs(3);
        let mut allowed = false;
        let mut pictures = 0;
        loop {
            match wire.rx.recv_deadline(end)? {
                Msg::Allow(1) => allowed = true,
                Msg::Picture { id: 1, last: true, .. } => {
                    assert!(allowed);
                    pictures += 1;
                    if !caps.frame_pulse && pictures == 2 { break; }
                }
                Msg::FramePulse { id: 1, x, y, .. } => {
                    assert!(caps.frame_pulse && allowed && pictures == 1);
                    assert_eq!((x, y), (123, 456));
                    break;
                }
                Msg::Ping | Msg::Displays(..) | Msg::Picture { id: 1, .. } => {}
                msg => anyhow::bail!("unexpected share message: {msg:?}"),
            }
        }
        wire.send(Msg::Stop(1))?;
        wait(&host, "stopped share", |m| m.sharing.is_none() && m.frame.is_none()
            && m.frame_tag.is_none() && m.frame_cursor.is_none())?;
    }
    Ok(())
}

#[test]
fn negotiated_chat_and_file_shelf_preserve_queue_and_require_consent() -> Result<()> {
    use crate::features::{self, Action};

    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let first = root.join("notes.txt");
    let second = root.join("archive.bin");
    let third = root.join("extra.txt");
    let first_bytes = b"first-shelf-file".to_vec();
    let second_bytes: Vec<u8> = (0..70_000u32).map(|i| (i % 251) as u8).collect();
    fs::write(&first, &first_bytes)?;
    fs::write(&second, &second_bytes)?;
    fs::write(&third, b"extra")?;

    // Unencrypted direct pair negotiates chat/desktop/viewer but never enables file shelf.
    {
        let clear = Pair::modes(&root.join("clear"), false, false, false)?;
        clear.confirm()?;
        for app in [&clear.a, &clear.b] {
            wait(app, "clear caps negotiated", |m| m.link.extra.caps.chat)?;
            let caps = app.lock().unwrap().link.extra.caps;
            assert!(caps.chat && !caps.shelf && caps.desktop && caps.viewer);
        }
        clear.a.lock().unwrap().stage(vec![first.clone()])?;
        cmd(&clear.a, Cmd::Extra(Action::Publish(true)))?;
        cmd(&clear.a, Cmd::Extra(Action::Chat("clear-barrier".into())))?;
        wait(&clear.b, "clear chat delivered", |m| {
            m.link.extra.messages.len() == 1
        })?;
        assert_eq!(clear.a.lock().unwrap().link.extra.published, 0);
        assert_eq!(clear.b.lock().unwrap().link.extra.remote_id, 0);
        assert!(clear.b.lock().unwrap().link.extra.remote.is_empty());
    }

    // Encrypted loopback pair (via local relay / session::connect so disconnect resets Link).
    let pair = Pair::start(&root.join("enc"), true)?;
    pair.confirm()?;
    for app in [&pair.a, &pair.b] {
        wait(app, "encrypted caps negotiated", |m| m.link.extra.caps.chat)?;
        let caps = app.lock().unwrap().link.extra.caps;
        assert!(caps.chat && caps.shelf && caps.desktop && caps.viewer);
    }

    // Chat validation, boundary length (1024 ok, 1025 rejected), and bidirectional delivery.
    {
        let m = pair.a.lock().unwrap();
        for bad in [" \t", "line\n2", "\u{202e}rtl", &"a".repeat(1025)] {
            assert!(features::action(&m, "chat", 0, bad.to_owned(), false).is_err());
        }
    }
    for bad in [" \t", "line\n2", "\u{202e}rtl", &"a".repeat(1025)] {
        cmd(&pair.a, Cmd::Extra(Action::Chat(bad.to_owned())))?;
    }
    let max_line = "a".repeat(1024);
    cmd(&pair.a, Cmd::Extra(Action::Chat("你好 Alpha".into())))?;
    cmd(&pair.a, Cmd::Extra(Action::Chat(max_line.clone())))?;
    wait(&pair.b, "two valid chats received", |m| {
        m.link.extra.messages.len() == 2
    })?;
    cmd(&pair.b, Cmd::Extra(Action::Chat("收到 Beta".into())))?;
    for app in [&pair.a, &pair.b] {
        wait(app, "three bidirectional chats", |m| {
            m.link.extra.messages.len() == 3
        })?;
    }
    {
        let a = pair.a.lock().unwrap();
        let a_msgs: Vec<_> = a
            .link
            .extra
            .messages
            .iter()
            .map(|l| (l.mine, l.text.as_str()))
            .collect();
        assert_eq!(
            a_msgs,
            vec![
                (true, "你好 Alpha"),
                (true, max_line.as_str()),
                (false, "收到 Beta"),
            ]
        );
        let b = pair.b.lock().unwrap();
        let b_msgs: Vec<_> = b
            .link
            .extra
            .messages
            .iter()
            .map(|l| (l.mine, l.text.as_str()))
            .collect();
        assert_eq!(
            b_msgs,
            vec![
                (false, "你好 Alpha"),
                (false, max_line.as_str()),
                (true, "收到 Beta"),
            ]
        );
    }

    // Host stages 2 files, publishes shelf, and locks queue mutations & full-queue send.
    pair.a
        .lock()
        .unwrap()
        .stage(vec![first.clone(), second.clone()])?;
    cmd(&pair.a, Cmd::Extra(Action::Publish(true)))?;
    wait(&pair.a, "host published shelf", |m| {
        m.link.extra.published != 0
    })?;
    wait(&pair.b, "peer received shelf items", |m| {
        m.link.extra.remote_id != 0 && m.link.extra.remote.len() == 2
    })?;
    let remote_id = pair.b.lock().unwrap().link.extra.remote_id;
    assert_eq!(remote_id, pair.a.lock().unwrap().link.extra.published);
    {
        let m = pair.b.lock().unwrap();
        assert_eq!(m.link.extra.remote[0].name, "notes.txt");
        assert_eq!(m.link.extra.remote[0].size, first_bytes.len() as u64);
        assert_eq!(m.link.extra.remote[1].name, "archive.bin");
        assert_eq!(m.link.extra.remote[1].size, second_bytes.len() as u64);
    }
    {
        let mut m = pair.a.lock().unwrap();
        assert!(m.stage(vec![third.clone()]).is_err());
        assert!(crate::desktop::edit_queue(&mut m, true, 0).is_err());
        assert!(crate::desktop::edit_queue(&mut m, false, 0).is_err());
        assert_eq!(m.queue.len(), 2);
    }
    cmd(&pair.a, Cmd::Send)?;
    wait(&pair.a, "full-queue send refused while published", |m| {
        m.note.1.contains("请先撤回共享文件列表")
    })?;
    assert!(pair.a.lock().unwrap().outgoing.is_none());
    assert!(pair.b.lock().unwrap().incoming.is_none());

    // Peer fetches slot 1 -> host denies -> peer waiting returns to 0 with no incoming offer.
    cmd(&pair.b, Cmd::Extra(Action::Fetch(remote_id, 1)))?;
    wait(&pair.b, "peer waiting for denied fetch", |m| {
        m.link.extra.waiting != 0
    })?;
    wait(&pair.a, "host received fetch pick", |m| {
        m.link.extra.pick.is_some()
    })?;
    let denied_pick = pair.a.lock().unwrap().link.extra.pick.unwrap();
    assert_eq!(denied_pick.slot, 1);
    cmd(
        &pair.a,
        Cmd::Extra(Action::AnswerFetch(denied_pick.id, false)),
    )?;
    wait(&pair.a, "host cleared denied pick", |m| {
        m.link.extra.pick.is_none()
    })?;
    wait(&pair.b, "peer saw fetch denial", |m| {
        m.link.extra.waiting == 0
    })?;
    assert!(pair.b.lock().unwrap().incoming.is_none());
    assert!(pair.a.lock().unwrap().outgoing.is_none());

    // Peer fetches slot 1 again -> host approves -> single-file Offer -> queue preserved!
    cmd(&pair.b, Cmd::Extra(Action::Fetch(remote_id, 1)))?;
    wait(&pair.a, "host received approved fetch pick", |m| {
        m.link.extra.pick.is_some()
    })?;
    let approved_pick = pair.a.lock().unwrap().link.extra.pick.unwrap();
    assert_eq!(approved_pick.slot, 1);
    assert_ne!(approved_pick.id, denied_pick.id);
    // Stale request ID must not approve the fresh fetch.
    cmd(
        &pair.a,
        Cmd::Extra(Action::AnswerFetch(denied_pick.id, true)),
    )?;
    cmd(
        &pair.a,
        Cmd::Extra(Action::AnswerFetch(approved_pick.id, true)),
    )?;
    let offer_id = offer(&pair.b)?;
    {
        let m = pair.b.lock().unwrap();
        let job = m.incoming.as_ref().unwrap();
        assert_eq!(job.items.len(), 1);
        assert_eq!(job.items[0].name, "archive.bin");
        assert_eq!(job.items[0].size, second_bytes.len() as u64);
        assert_eq!(m.link.extra.waiting, 0);
    }
    cmd(&pair.b, Cmd::Reply(offer_id, true))?;
    for app in [&pair.a, &pair.b] {
        wait(app, "shelf file transfer completed", |m| {
            m.history.len() == 1
        })?;
        let m = app.lock().unwrap();
        assert_eq!(m.history[0].result, "完成");
        assert!(m.incoming.is_none() && m.outgoing.is_none());
    }
    assert_eq!(fs::read(root.join("enc/Beta/archive.bin"))?, second_bytes);
    assert!(!root.join("enc/Beta/notes.txt").exists());
    {
        let m = pair.a.lock().unwrap();
        assert_eq!(m.queue.len(), 2);
        assert_eq!(m.queue[0].name, "notes.txt");
        assert_eq!(m.queue[1].name, "archive.bin");
        assert_eq!(m.link.extra.published, remote_id);
    }

    // Peer fetches slot 0 -> host withdraws shelf while pending -> explicit rejection + empty shelf.
    cmd(&pair.b, Cmd::Extra(Action::Fetch(remote_id, 0)))?;
    wait(&pair.b, "peer waiting for slot 0", |m| {
        m.link.extra.waiting != 0
    })?;
    wait(&pair.a, "host received slot 0 pick", |m| {
        m.link.extra.pick.is_some_and(|p| p.slot == 0)
    })?;
    let prev_note_seq = pair.b.lock().unwrap().note.0;
    cmd(&pair.a, Cmd::Extra(Action::Publish(false)))?;
    wait(&pair.a, "host withdrew shelf", |m| {
        m.link.extra.published == 0 && m.link.extra.pick.is_none()
    })?;
    wait(&pair.b, "peer saw withdrawal and fetch rejection", |m| {
        m.link.extra.waiting == 0
            && m.link.extra.remote_id == 0
            && m.link.extra.remote.is_empty()
    })?;
    {
        let m = pair.b.lock().unwrap();
        assert!(m.incoming.is_none());
        assert!(m.note.0 > prev_note_seq);
        assert!(
            m.note.1.contains("取件未获同意"),
            "expected explicit FetchResult rejection notice, got: {}",
            m.note.1
        );
    }

    // Disconnecting resets chat history, shelf state, and capabilities on both peers.
    pair.a
        .lock()
        .unwrap()
        .link
        .cancel
        .store(true, Ordering::Release);
    for app in [&pair.a, &pair.b] {
        wait_disconnected(app, "chat and shelf reset")?;
        let m = app.lock().unwrap();
        assert!(m.link.extra.messages.is_empty());
        assert_eq!(m.link.extra.published, 0);
        assert_eq!(m.link.extra.remote_id, 0);
        assert!(m.link.extra.remote.is_empty());
        assert_eq!(m.link.extra.waiting, 0);
        assert!(m.link.extra.pick.is_none());
        assert!(!m.link.extra.caps.chat && !m.link.extra.caps.shelf);
    }
    Ok(())
}

#[test]
fn remote_desktop_display_switch_quality_and_unicode_input() -> Result<()> {
    use crate::{features::Action, input::{Button, InputEvent}, video::{Bitrate, FrameRate, PictureMode, Quality, Resolution}, wire::Msg};

    let tmp = tempfile::tempdir()?;
    let expected_displays: Vec<String> = crate::screen::choices()
        .into_iter()
        .map(|c| c.label)
        .collect();
    assert_eq!(expected_displays.len(), 2);

    let pair = Pair::modes(&tmp.path().join("pair"), false, true, true)?;
    pair.confirm()?;
    for app in [&pair.a, &pair.b] {
        wait(app, "caps negotiated", |m| {
            m.link.extra.caps.desktop && m.link.extra.caps.viewer && m.link.extra.caps.frame_rate
        })?;
    }

    // Start view session and verify host advertises both synthetic monitors with current == 0.
    cmd(&pair.a, Cmd::Request("view".into()))?;
    wait(&pair.b, "initial view offer", |m| {
        m.sharing
            .as_ref()
            .is_some_and(|s| s.phase == "offer" && s.side == "view")
    })?;
    let id = {
        let m = pair.b.lock().unwrap();
        assert!(m.link.extra.view.requested.is_empty());
        m.sharing.as_ref().unwrap().id
    };
    cmd(&pair.a, Cmd::Extra(Action::FrameRate(id, FrameRate::try_from("5".to_owned()).unwrap())))?;
    cmd(&pair.a, Cmd::Extra(Action::Resolution(id, Resolution::R480)))?;
    cmd(&pair.a, Cmd::Extra(Action::Bitrate(id, Bitrate::try_from(4000).unwrap())))?;
    cmd(&pair.a, Cmd::Extra(Action::Chat("rate-before-approval".into())))?;
    wait(&pair.b, "pre-approval rate barrier", |m| {
        m.link.extra.messages.back().is_some_and(|l| l.text == "rate-before-approval")
    })?;
    assert_eq!(pair.a.lock().unwrap().link.extra.view.frame_rate, FrameRate::AUTO);
    assert_eq!(pair.b.lock().unwrap().link.extra.view.frame_rate, FrameRate::AUTO);
    for app in [&pair.a, &pair.b] {
        let m = app.lock().unwrap();
        assert_eq!(m.link.extra.view.resolution, Resolution::Auto);
        assert_eq!(m.link.extra.view.bitrate, Bitrate::default());
    }
    cmd(&pair.b, Cmd::Permit(id, true))?;
    wait(&pair.a, "initial displays and frame", |m| {
        m.frame.is_some()
            && m.link.extra.view.displays == expected_displays
            && m.link.extra.view.current == 0
    })?;

    // Default snapshot has absolute clicks, but no mouse movement or drag events.
    {
        let m = pair.b.lock().unwrap();
        assert_eq!(m.link.extra.view.picture_mode, PictureMode::Snapshot);
        assert!(!crate::features::desktop_input_allowed(&m, &InputEvent::Point { x: 4, y: 5 }));
        assert!(!crate::features::desktop_input_allowed(&m, &InputEvent::Mouse { button: Button::Left, down: true }));
    }
    cmd(&pair.a, Cmd::ViewInput(id, InputEvent::Click { x: 4, y: 5, button: Button::Left }))?;
    // Independent quality, picture-mode and extended frame-rate changes reach the authorized host.
    cmd(&pair.a, Cmd::Extra(Action::PictureMode(id, PictureMode::Stream)))?;
    let rate = FrameRate::try_from("73".to_owned()).unwrap();
    let bitrate = Bitrate::try_from(12457).unwrap();
    cmd(&pair.a, Cmd::Extra(Action::FrameRate(id, rate)))?;
    cmd(&pair.a, Cmd::Extra(Action::Bitrate(id, bitrate)))?;
    cmd(&pair.a, Cmd::Extra(Action::Quality(id, Quality::Sharp)))?;
    cmd(&pair.a, Cmd::Extra(Action::Resolution(id, Resolution::R1080)))?;
    for app in [&pair.a, &pair.b] {
        wait(app, "quality changed to Sharp", |m| {
            m.link.extra.view.quality == Quality::Sharp && m.link.extra.view.frame_rate == rate
                && m.link.extra.view.bitrate == bitrate
                && m.link.extra.view.picture_mode == PictureMode::Stream
                && m.link.extra.view.resolution == Resolution::R1080
        })?;
    }

    // Unicode input on negotiated session stays healthy and keeps streaming frames.
    pair.a.lock().unwrap().frame = None;
    cmd(
        &pair.a,
        Cmd::ViewInput(id, InputEvent::Unicode("你好🙂".into())),
    )?;
    cmd(&pair.a, Cmd::Extra(Action::Chat("unicode-barrier".into())))?;
    wait(&pair.b, "host processed Unicode input", |m| {
        m.link
            .extra
            .messages
            .back()
            .is_some_and(|l| l.text == "unicode-barrier")
    })?;
    wait(&pair.a, "frames continue after Unicode input", |m| {
        m.frame.is_some()
    })?;
    assert_eq!(
        pair.b.lock().unwrap().sharing.as_ref().unwrap().phase,
        "receiving"
    );

    // Display switch stops old stream, shows exact requested monitor label on host consent modal,
    // rejects stale Permit(id, true), and clears view.requested + updates Displays on Permit(new_id, true).
    cmd(&pair.a, Cmd::Extra(Action::Switch(id, 1)))?;
    wait(&pair.b, "host display switch offer", |m| {
        m.sharing
            .as_ref()
            .is_some_and(|s| s.id != id && s.phase == "offer" && s.side == "view")
    })?;
    let new_id = {
        let m = pair.b.lock().unwrap();
        assert_eq!(m.link.extra.view.requested, expected_displays[1]);
        assert_eq!(m.link.extra.view.frame_rate, FrameRate::AUTO);
        assert_eq!(m.link.extra.view.resolution, Resolution::Auto);
        assert_eq!(m.link.extra.view.bitrate, Bitrate::default());
        m.sharing.as_ref().unwrap().id
    };
    assert_ne!(new_id, id);
    wait(&pair.a, "viewer awaiting switched display", |m| {
        m.sharing
            .as_ref()
            .is_some_and(|s| s.id == new_id && s.phase == "asking")
    })?;
    assert!(pair.a.lock().unwrap().frame.is_none());

    // Stale permission for the prior stream ID must not approve the switch.
    cmd(&pair.b, Cmd::Permit(id, true))?;
    cmd(
        &pair.b,
        Cmd::Extra(Action::Chat("stale-permit-barrier".into())),
    )?;
    wait(&pair.a, "stale permit barrier", |m| {
        m.link
            .extra
            .messages
            .back()
            .is_some_and(|l| l.text == "stale-permit-barrier")
    })?;
    {
        let host = pair.b.lock().unwrap();
        assert_eq!(host.sharing.as_ref().unwrap().phase, "offer");
        assert_eq!(host.link.extra.view.requested, expected_displays[1]);
        let viewer = pair.a.lock().unwrap();
        assert_eq!(viewer.sharing.as_ref().unwrap().phase, "asking");
        assert!(viewer.frame.is_none());
    }

    cmd(&pair.b, Cmd::Permit(new_id, true))?;
    wait(&pair.b, "host receiving switched display", |m| {
        m.sharing
            .as_ref()
            .is_some_and(|s| s.id == new_id && s.phase == "receiving")
    })?;
    assert!(pair.b.lock().unwrap().link.extra.view.requested.is_empty());
    wait(&pair.a, "viewer streaming switched display", |m| {
        m.frame.is_some()
            && m.sharing
                .as_ref()
                .is_some_and(|s| s.id == new_id && s.phase == "sending")
            && m.link.extra.view.displays == expected_displays
            && m.link.extra.view.current == 1
    })?;

    cmd(&pair.b, Cmd::Stop(new_id))?;
    for app in [&pair.a, &pair.b] {
        wait(app, "stopped before unattended check", |m| {
            m.sharing.is_none()
        })?;
    }

    // Under temporary unattended lease, Displays are never advertised to the viewer.
    cmd(&pair.b, Cmd::Unattended(true))?;
    wait(&pair.b, "unattended lease armed", |m| {
        m.unattended_seconds > 0
    })?;
    cmd(&pair.a, Cmd::Request("view".into()))?;
    wait(&pair.a, "unattended view frame", |m| m.frame.is_some())?;
    let unattended_id = pair.a.lock().unwrap().sharing.as_ref().unwrap().id;
    cmd(
        &pair.b,
        Cmd::Extra(Action::Chat("unattended-displays-barrier".into())),
    )?;
    wait(&pair.a, "unattended displays barrier", |m| {
        m.link
            .extra
            .messages
            .back()
            .is_some_and(|l| l.text == "unattended-displays-barrier")
    })?;
    assert!(pair.a.lock().unwrap().link.extra.view.displays.is_empty());
    cmd(&pair.a, Cmd::Extra(Action::Switch(unattended_id, 1)))?;
    cmd(
        &pair.a,
        Cmd::Extra(Action::Chat("unattended-switch-barrier".into())),
    )?;
    wait(&pair.b, "unattended switch barrier", |m| {
        m.link
            .extra
            .messages
            .back()
            .is_some_and(|l| l.text == "unattended-switch-barrier")
    })?;
    assert_eq!(
        pair.b.lock().unwrap().sharing.as_ref().unwrap().id,
        unattended_id
    );
    assert_eq!(
        pair.b.lock().unwrap().sharing.as_ref().unwrap().phase,
        "receiving"
    );

    // A raw negotiated peer sending SwitchDisplay during an unattended lease is explicitly
    // rejected with Stop(new_id), never receives Displays, and leaves the active share intact.
    {
        let (host, wire) = open_raw_host(&tmp.path().join("raw-unattended"), true, true)?;
        cmd(&host, Cmd::Unattended(true))?;
        wait(&host, "raw host unattended", |m| m.unattended_seconds > 0)?;
        wire.send(Msg::Control(1, "view".into()))?;
        loop {
            match wire.rx.recv_timeout(Duration::from_secs(3))? {
                Msg::Ping => continue,
                Msg::Allow(1) => break,
                Msg::Displays(..) => anyhow::bail!("Displays advertised during unattended lease"),
                other => anyhow::bail!("unexpected message before Allow(1): {other:?}"),
            }
        }
        wire.send(Msg::Event(1, InputEvent::Begin))?;
        wire.send(Msg::SwitchDisplay(3, 1, 1))?;
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let left = deadline
                .checked_duration_since(Instant::now())
                .ok_or_else(|| anyhow::anyhow!("timed out waiting for Stop(3)"))?;
            match wire.rx.recv_timeout(left)? {
                Msg::Ping | Msg::Picture { id: 1, .. } => continue,
                Msg::Stop(3) => break,
                Msg::Displays(..) => anyhow::bail!("Displays advertised during unattended lease"),
                other => anyhow::bail!("unexpected message on unattended switch: {other:?}"),
            }
        }
        {
            let m = host.lock().unwrap();
            let s = m.sharing.as_ref().unwrap();
            assert_eq!((s.id, s.phase, s.side.as_str()), (1, "receiving", "view"));
            assert!(m.link.extra.view.requested.is_empty());
        }
        host.lock()
            .unwrap()
            .link
            .cancel
            .store(true, Ordering::Release);
    }

    // A non-negotiated legacy peer sending InputEvent::Unicode must be rejected and disconnected.
    {
        let (host, wire) = open_raw_host(&tmp.path().join("raw-legacy"), false, false)?;
        wire.send(Msg::Control(1, "view".into()))?;
        wait(&host, "legacy view offer", |m| {
            m.sharing
                .as_ref()
                .is_some_and(|s| s.id == 1 && s.phase == "offer")
        })?;
        cmd(&host, Cmd::Permit(1, true))?;
        loop {
            match wire.rx.recv_timeout(Duration::from_secs(3))? {
                Msg::Ping => continue,
                Msg::Allow(1) => break,
                Msg::Displays(..) => anyhow::bail!("legacy peer must not receive Displays"),
                other => anyhow::bail!("unexpected message for legacy peer: {other:?}"),
            }
        }
        wire.send(Msg::Event(1, InputEvent::Begin))?;
        wire.send(Msg::Event(1, InputEvent::Unicode("你好".into())))?;
        wait_disconnected(&host, "legacy Unicode rejected")?;
        assert!(
            host.lock().unwrap().note.1.contains("输入能力未协商"),
            "unexpected disconnect note: {}",
            host.lock().unwrap().note.1
        );
    }

    Ok(())
}

#[cfg(windows)]
#[test]
fn native_h264_access_units_cross_rtp_loopback() -> anyhow::Result<()> {
    use crate::windows_h264::{Backend, Config, Encoder, Pixels, Plane, Submitted};
    use linkloom_rtc::media_track::{probe_h264_loopback, EncodedVideo};

    let mut encoder = Encoder::open(Config {
        width: 320, height: 192, fps: 30, bitrate: 1_500_000, backend: Backend::Software,
    })?;
    let mut pixels = vec![0; 320 * 192 * 4];
    let mut units = Vec::new();
    let mut profile = None;
    let mut accepted = 0;
    let limit = std::time::Instant::now() + Duration::from_secs(5);
    let mut requested = false;
    while units.len() < 8 && std::time::Instant::now() < limit {
        if let Some(unit) = encoder.receive()? {
            if units.is_empty() {
                anyhow::ensure!(unit.keyframe, "encoder must start at an IDR");
                profile = unit.profile_level_id;
            }
            if units.len() == 4 {
                anyhow::ensure!(unit.keyframe, "requested encoder IDR was not produced");
            }
            units.push(EncodedVideo {
                annex_b: unit.annex_b.into(),
                duration: Duration::from_nanos(u64::try_from(unit.duration_100ns)? * 100),
            });
        }
        if accepted == 4 && !requested {
            encoder.request_keyframe()?;
            requested = true;
        }
        if accepted < 12 {
            pixels.fill((accepted * 17) as u8);
            if encoder.submit(Pixels::Bgra(Plane { data: &pixels, pitch: 320 * 4 }))? == Submitted::Accepted {
                accepted += 1;
                continue;
            }
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    anyhow::ensure!(units.len() == 8, "did not encode eight synthetic frames");
    let profile = profile.ok_or_else(|| anyhow::anyhow!("missing SPS profile"))?;
    let received = probe_h264_loopback(&format!("{profile:06x}"), units)?;
    anyhow::ensure!(received.len() == 8 && received[0].keyframe && received[4].keyframe,
        "RTP stream lost frames or did not preserve both IDRs");
    Ok(())
}

#[cfg(all(windows, target_env = "msvc"))]
#[test]
fn webrtc_session_streams_h264_recovers_on_pli_and_handles_reconfig() -> Result<()> {
    use crate::{features, video::FrameCodec};

    let tmp = tempfile::tempdir()?;
    let p = Pair::modes_with_rtc(tmp.path(), false, true, true, [true, true])?;
    p.confirm()?;
    for app in [&p.a, &p.b] {
        wait(app, "WebRTC route with H.264 capability", |m| {
            m.link.phase == "ready"
                && m.link.route == "WebRTC 直连"
                && m.link.extra.caps.h264_video
        })?;
    }

    cmd(&p.b, Cmd::Request("view".into()))?;
    wait(&p.a, "host view offer", |m| {
        m.sharing.as_ref().is_some_and(|s| s.phase == "offer" && s.side == "view")
    })?;
    let id = p.a.lock().unwrap().sharing.as_ref().unwrap().id;
    cmd(&p.a, Cmd::Permit(id, true))?;

    let h264_deadline = Instant::now() + Duration::from_secs(12);
    loop {
        let ready = {
            let m = p.b.lock().unwrap();
            let decoded = m.h264_test_hooks.frames_decoded.load(Ordering::Acquire);
            let is_h264 = m.frame.as_ref().is_some_and(|f| {
                f.codec == FrameCodec::H264 && f.jpeg.starts_with(b"BM") && f.encoded_bytes > 0
            });
            decoded >= 1 && is_h264
        };
        if ready {
            break;
        }
        ensure!(
            Instant::now() < h264_deadline,
            "timed out waiting for decoded H.264 frame"
        );
        thread::sleep(Duration::from_millis(20));
    }

    let decoded_before = p.b.lock().unwrap().h264_test_hooks.frames_decoded.load(Ordering::Acquire);
    let pli_before = p.a.lock().unwrap().h264_test_hooks.pli_received.load(Ordering::Acquire);
    p.b.lock()
        .unwrap()
        .h264_test_hooks
        .request_keyframe
        .store(true, Ordering::Release);

    let pli_deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let pli_seen = p.a.lock().unwrap().h264_test_hooks.pli_received.load(Ordering::Acquire);
        let decoded_now = p.b.lock().unwrap().h264_test_hooks.frames_decoded.load(Ordering::Acquire);
        if pli_seen > pli_before && decoded_now > decoded_before + 1 {
            break;
        }
        ensure!(
            Instant::now() < pli_deadline,
            "timed out waiting for PLI recovery (pli {pli_before}->{pli_seen}, decoded {decoded_before}->{decoded_now})"
        );
        thread::sleep(Duration::from_millis(20));
    }

    for rate in ["15", "30"] {
        {
            let m = p.b.lock().unwrap();
            features::action(&m, "frameRate", id, rate.into(), false)?;
        }
        wait(&p.a, "host frame rate updated", |m| {
            String::from(m.link.extra.view.frame_rate) == rate
        })?;
        let count_at_reconfig = p
            .b
            .lock()
            .unwrap()
            .h264_test_hooks
            .frames_decoded
            .load(Ordering::Acquire);
        let reconfig_deadline = Instant::now() + Duration::from_secs(12);
        loop {
            let resumed = {
                let m = p.b.lock().unwrap();
                let decoded = m.h264_test_hooks.frames_decoded.load(Ordering::Acquire);
                let is_h264 = m
                    .frame
                    .as_ref()
                    .is_some_and(|f| f.codec == FrameCodec::H264 && f.jpeg.starts_with(b"BM"));
                decoded > count_at_reconfig && is_h264
            };
            if resumed {
                break;
            }
            ensure!(
                Instant::now() < reconfig_deadline,
                "timed out waiting for H.264 stream after reconfigure to {rate} fps"
            );
            thread::sleep(Duration::from_millis(20));
        }
    }

    cmd(&p.a, Cmd::Stop(id))?;
    for app in [&p.a, &p.b] {
        wait(app, "sharing cleared after H.264 stop", |m| {
            m.sharing.is_none() && m.frame.is_none()
        })?;
    }
    Ok(())
}

#[cfg(all(windows, target_env = "msvc"))]
#[test]
fn webrtc_session_falls_back_to_jpeg_when_h264_unavailable_or_rejected() -> Result<()> {
    use crate::video::FrameCodec;

    // 1. Plain TCP LAN keeps JPEG frames.
    {
        let tmp = tempfile::tempdir()?;
        let p = Pair::modes_with_rtc(tmp.path(), false, true, true, [false, false])?;
        p.confirm()?;
        wait(&p.a, "TCP route ready", |m| m.link.phase == "ready" && m.link.route == "局域网")?;
        cmd(&p.b, Cmd::Request("view".into()))?;
        wait(&p.a, "host view offer", |m| {
            m.sharing.as_ref().is_some_and(|s| s.phase == "offer" && s.side == "view")
        })?;
        let id = p.a.lock().unwrap().sharing.as_ref().unwrap().id;
        cmd(&p.a, Cmd::Permit(id, true))?;
        wait(&p.b, "JPEG frame over TCP", |m| {
            m.frame.as_ref().is_some_and(|f| {
                f.codec == FrameCodec::Jpeg
                    && f.jpeg.starts_with(&[0xFF, 0xD8, 0xFF])
                    && f.jpeg.ends_with(&[0xFF, 0xD9])
            })
        })?;
        cmd(&p.a, Cmd::Stop(id))?;
        for app in [&p.a, &p.b] {
            wait(app, "TCP view stopped", |m| m.sharing.is_none() && m.frame.is_none())?;
        }
    }

    // 2. WebRTC direct where viewer rejects H.264 offer falls back cleanly to JPEG.
    {
        let tmp = tempfile::tempdir()?;
        let p = Pair::modes_with_rtc(tmp.path(), false, true, true, [true, true])?;
        p.confirm()?;
        for app in [&p.a, &p.b] {
            wait(app, "WebRTC route ready", |m| {
                m.link.phase == "ready"
                    && m.link.route == "WebRTC 直连"
                    && m.link.extra.caps.h264_video
            })?;
        }
        p.b.lock()
            .unwrap()
            .h264_test_hooks
            .reject_offer
            .store(true, Ordering::Release);
        cmd(&p.b, Cmd::Request("view".into()))?;
        wait(&p.a, "host view offer", |m| {
            m.sharing.as_ref().is_some_and(|s| s.phase == "offer" && s.side == "view")
        })?;
        let id = p.a.lock().unwrap().sharing.as_ref().unwrap().id;
        cmd(&p.a, Cmd::Permit(id, true))?;
        wait(&p.b, "fallback count incremented", |m| {
            m.h264_test_hooks.fallback_count.load(Ordering::Acquire) >= 1
        })?;
        wait(&p.b, "JPEG frame after H.264 offer rejection", |m| {
            m.frame.as_ref().is_some_and(|f| {
                f.codec == FrameCodec::Jpeg
                    && f.jpeg.starts_with(&[0xFF, 0xD8, 0xFF])
                    && f.jpeg.ends_with(&[0xFF, 0xD9])
            })
        })?;
        cmd(&p.a, Cmd::Stop(id))?;
        for app in [&p.a, &p.b] {
            wait(app, "fallback view stopped", |m| m.sharing.is_none() && m.frame.is_none())?;
        }
    }

    Ok(())
}
