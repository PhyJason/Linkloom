//! Shared client-only account state. Never expose the token via the UI bridge.
use crate::model::Shared;
use anyhow::{ensure, Result};
use linkloom_accounts::{Client, Session};
use serde::{Serialize, Serializer};
use std::{sync::Arc, thread, time::Duration};

#[derive(Default)]
pub struct State {
    signed_in: Option<Arc<Identity>>,
    busy: bool,
    status: &'static str,
}

pub(crate) struct Identity {
    client: Client,
    origin: String,
    session: Session,
}

impl Serialize for State {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct View<'a> {
            user: &'a str,
            origin: &'a str,
            busy: bool,
            status: &'a str,
        }
        let active = self
            .signed_in
            .as_ref()
            .filter(|i| i.session.expires_in_secs() > 0);
        View {
            user: active.map_or("", |i| i.session.username()),
            origin: active.map_or("", |i| i.origin.as_str()),
            busy: self.busy,
            status: if self.signed_in.is_some() && active.is_none() {
                "登录已过期，请重新登录"
            } else {
                self.status
            },
        }
        .serialize(serializer)
    }
}

impl State {
    pub(crate) fn for_pair(&self) -> Option<Arc<Identity>> {
        self.signed_in.as_ref().filter(|i| i.session.expires_in_secs() > 0).cloned()
    }
}

pub(crate) fn verify_pair(app: &Shared, identity: Arc<Identity>, channel: String, dial: bool) -> crossbeam_channel::Receiver<bool> {
    let (tx, rx) = crossbeam_channel::bounded(1);
    let app = app.clone();
    let _ = thread::Builder::new().name("aislope-account-pair".into()).spawn(move || {
        let mut matched = false;
        for _ in 0..8 {
            if !app.lock().unwrap().account.for_pair().is_some_and(|i| Arc::ptr_eq(&i, &identity)) {
                break;
            }
            match identity.client.match_pair(&identity.session, channel.clone(), dial) {
                Ok(true) => { matched = true; break; }
                Ok(false) if !dial => thread::sleep(Duration::from_millis(320)),
                _ => break,
            }
        }
        let still_signed_in = app.lock().unwrap().account.for_pair()
            .is_some_and(|i| Arc::ptr_eq(&i, &identity));
        let _ = tx.send(matched && still_signed_in);
    });
    rx
}

enum Job {
    Login {
        client: Client,
        origin: String,
        username: String,
        password: zeroize::Zeroizing<String>,
    },
    Refresh(Arc<Identity>),
    Logout(Arc<Identity>),
}

impl Job {
    fn run(self) -> (Option<Arc<Identity>>, &'static str) {
        match self {
            Self::Login {
                client,
                origin,
                username,
                password,
            } => match client.login(&username, &password) {
                Ok(session) => (
                    Some(Arc::new(Identity {
                        client,
                        origin,
                        session,
                    })),
                    "已登录自建账号",
                ),
                Err(_) => (None, "登录失败，请核对账号、密码、服务器证书和网络"),
            },
            Self::Refresh(i) => match i.client.whoami(&i.session) {
                Ok(name) if name == i.session.username() => (Some(i), "登录状态有效"),
                _ => (None, "无法验证登录，已在本机退出，请重新登录"),
            },
            Self::Logout(i) => match i.client.logout(&i.session) {
                Ok(()) => (None, "已退出账号"),
                Err(_) => (None, "已在本机退出；服务器未确认撤销，会话将按期过期"),
            },
        }
    }
}

pub fn action(
    app: &Shared,
    op: &str,
    sid: u32,
    origin: String,
    username: String,
    password: String,
) -> Result<()> {
    let password = zeroize::Zeroizing::new(password);
    let mut m = app.lock().unwrap();
    ensure!(!m.stopped && !m.mini && m.sid == sid, "设备连接状态已改变");
    ensure!(!m.account.busy, "请等待账号请求完成");
    let job = match op {
        "accountLogin" => {
            ensure!(m.link.phase.is_empty(), "请先断开设备，再输入账号密码");
            ensure!(
                username.len() <= 64
                    && !username.is_empty()
                    && password.len() <= 256
                    && !password.is_empty(),
                "请核对用户名和密码长度"
            );
            ensure!(origin.len() <= 255, "账号服务器地址过长");
            let origin = origin.trim().trim_end_matches('/').to_owned();
            let client = Client::new(&origin).map_err(|_| {
                anyhow::anyhow!("请输入可信的 HTTPS 账号服务器地址，不含路径和账号密码")
            })?;
            let origin = client.origin().to_owned();
            ensure!(
                m.account
                    .signed_in
                    .as_ref()
                    .is_none_or(|i| i.session.expires_in_secs() == 0),
                "请先退出当前账号"
            );
            m.account.signed_in = None;
            Job::Login {
                client,
                origin,
                username,
                password,
            }
        }
        "accountRefresh" | "accountLogout" => {
            let i = m
                .account
                .signed_in
                .take()
                .ok_or_else(|| anyhow::anyhow!("当前没有登录账号"))?;
            if op == "accountLogout" {
                Job::Logout(i)
            } else {
                Job::Refresh(i)
            }
        }
        _ => anyhow::bail!("账号操作不可用"),
    };
    m.account.busy = true;
    m.account.status = "正在请求账号服务器";
    let app = app.clone();
    thread::Builder::new()
        .name("linkloom-account".into())
        .spawn(move || {
            let (identity, status) = job.run();
            let mut m = app.lock().unwrap();
            m.account.busy = false;
            if !m.stopped {
                m.account.signed_in = identity;
                m.account.status = status;
                m.note(status);
            }
        })
        .inspect_err(|_| {
            m.account.busy = false;
            m.account.status = "无法发起账号请求";
        })?;
    Ok(())
}
