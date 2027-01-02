use crate::protocol::*;
use anyhow::{bail, ensure, Result};
use std::{
    io::Read,
    time::{Duration, Instant},
};
use ureq::{http::Response, Agent, Body};
use url::Url;
use zeroize::Zeroizing;

pub struct Client {
    origin: String,
    agent: Agent,
}

/// A short-lived credential scoped to the exact account-service origin.
/// The bearer is never serialized, printed or exposed to a UI.
pub struct Session {
    origin: String,
    username: String,
    token: Zeroizing<String>,
    valid_until: Instant,
}

impl Client {
    pub fn new(origin: &str) -> Result<Self> {
        Self::build(origin, false)
    }

    pub fn origin(&self) -> &str {
        &self.origin
    }

    fn build(origin: &str, test_loopback: bool) -> Result<Self> {
        ensure!(
            origin.len() <= 300
                && !origin.chars().any(char::is_whitespace)
                && !origin.contains(['@', '\\']),
            "账号服务地址只能包含 HTTPS 主机和端口"
        );
        let parsed = Url::parse(origin).map_err(|_| anyhow::anyhow!("账号服务地址无效"))?;
        let allow_local = cfg!(test)
            && test_loopback
            && parsed.scheme() == "http"
            && parsed.host_str() == Some("127.0.0.1");
        ensure!(
            (parsed.scheme() == "https" || allow_local)
                && parsed.host().is_some()
                && parsed.path() == "/"
                && parsed.query().is_none()
                && parsed.fragment().is_none()
                && parsed.username().is_empty()
                && parsed.password().is_none(),
            "账号服务地址需为 HTTPS，不带路径、参数或凭据"
        );
        // The ring provider builds with the existing Android NDK toolchain.
        // TLS certificate validation stays enabled and uses WebPKI roots.
        #[allow(deprecated)]
        let provider = rustls::crypto::ring::default_provider();
        let tls = ureq::tls::TlsConfig::builder()
            .unversioned_rustls_crypto_provider(std::sync::Arc::new(provider))
            .build();
        let config = Agent::config_builder()
            .tls_config(tls)
            .https_only(!allow_local)
            .max_redirects(0)
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(4)))
            .timeout_global(Some(Duration::from_secs(9)))
            .build();
        Ok(Self {
            origin: parsed.origin().ascii_serialization(),
            agent: config.into(),
        })
    }

    pub fn login(&self, username: &str, password: &str) -> Result<Session> {
        ensure!(valid_username(username), "请输入 3–32 位小写账号");
        ensure!(valid_password(password), "密码格式不符");
        let mut response = self
            .agent
            .post(format!("{}{BASE}/login", self.origin))
            .header("accept", "application/json")
            .send_json(&Login {
                username: username.to_owned(),
                password,
            })
            .map_err(|_| anyhow::anyhow!("无法连接账号服务，请核对地址、信任的证书和网络"))?;
        match response.status().as_u16() {
            200 => {}
            401 => bail!("账号或密码不正确"),
            429 => bail!("尝试过于频繁，请稍后再试"),
            _ => bail!("账号服务暂时不可用"),
        }
        let body: SignedIn = read_json(&mut response)?;
        let token = Zeroizing::new(body.token);
        ensure!(
            body.username == username
                && valid_token(&token)
                && (1..=SESSION_TTL).contains(&body.expires_in),
            "账号服务返回的数据无效"
        );
        Ok(Session {
            origin: self.origin.clone(),
            username: body.username,
            token,
            valid_until: Instant::now() + Duration::from_secs(body.expires_in),
        })
    }

    /// Register one end of a device connection. The same origin must see
    /// both roles using distinct live sessions of the same account.
    pub fn match_pair(&self, session: &Session, channel: String, dial: bool) -> Result<bool> {
        ensure!(self.origin == session.origin && session.expires_in_secs() > 0, "登录已失效");
        let auth = Zeroizing::new(format!("Bearer {}", session.token.as_str()));
        let target = format!("{}{BASE}/pair", self.origin);
        let response = self.agent.post(&target)
            .header("authorization", auth.as_str())
            .send_json(&PairCheck { channel, dial })?;
        match response.status().as_u16() {
            204 => Ok(true),
            202 => Ok(false),
            _ => bail!("无法自动验证连接"),
        }
    }

    pub fn whoami(&self, session: &Session) -> Result<String> {
        ensure!(
            session.valid_until > Instant::now(),
            "会话已失效，请重新登录"
        );
        let mut response = self.call(session, "me", false)?;
        if response.status().as_u16() == 401 {
            bail!("会话已失效，请重新登录");
        }
        ensure!(response.status().as_u16() == 200, "账号服务暂时不可用");
        let me: Me = read_json(&mut response)?;
        ensure!(me.username == session.username, "账号服务返回的数据无效");
        Ok(me.username)
    }

    /// Revokes the token on the server. The caller should drop the local
    /// Session even if this returns an error (e.g. when offline).
    pub fn logout(&self, session: &Session) -> Result<()> {
        let response = self.call(session, "logout", true)?;
        ensure!(
            matches!(response.status().as_u16(), 204 | 401),
            "本机已可退出；服务器注销未确认，会话将自动过期"
        );
        Ok(())
    }

    fn call(&self, session: &Session, endpoint: &str, post: bool) -> Result<Response<Body>> {
        ensure!(self.origin == session.origin, "会话不属于当前账号服务");
        let url = format!("{}{BASE}/{endpoint}", self.origin);
        let auth = Zeroizing::new(format!("Bearer {}", session.token.as_str()));
        let res = if post {
            self.agent
                .post(url)
                .header("authorization", auth.as_str())
                .send_empty()
        } else {
            self.agent
                .get(url)
                .header("authorization", auth.as_str())
                .call()
        };
        res.map_err(|_| anyhow::anyhow!("无法连接账号服务，请检查网络"))
    }
}

impl Session {
    pub fn username(&self) -> &str {
        &self.username
    }

    pub fn expires_in_secs(&self) -> u64 {
        self.valid_until
            .saturating_duration_since(Instant::now())
            .as_secs()
    }
}

fn read_json<T: serde::de::DeserializeOwned>(response: &mut Response<Body>) -> Result<T> {
    let mut buf = Zeroizing::new(Vec::new());
    response
        .body_mut()
        .as_reader()
        .take(MAX_BODY as u64 + 1)
        .read_to_end(&mut buf)
        .map_err(|_| anyhow::anyhow!("账号服务返回的数据不完整"))?;
    ensure!(buf.len() <= MAX_BODY, "账号服务返回的数据超出限制");
    serde_json::from_slice(&buf).map_err(|_| anyhow::anyhow!("账号服务返回的数据无效"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_clean_https_origins_in_production() {
        assert_eq!(
            Client::new("https://account.example.test:444/")
                .unwrap()
                .origin(),
            "https://account.example.test:444"
        );
        for input in [
            "http://127.0.0.1:4321",
            "https://user@host",
            "https://host/login",
            "https://host/?password=",
            "https://host/#secret",
            "file:///tmp",
            "https://h\\a",
        ] {
            assert!(Client::new(input).is_err(), "{input}");
        }
    }

    #[cfg(feature = "server")]
    #[tokio::test]
    async fn localhost_login_revocation_and_boundary() {
        use crate::server::{app, Database};
        use axum::{
            extract::Request,
            middleware::{self, Next},
        };
        use tempfile::tempdir;
        let folder = tempdir().unwrap();
        let path = folder.path().join("accounts.sqlite3");
        let db = Database::init(&path).unwrap();
        let password = "local mock password";
        db.add_user("sample", password).unwrap();
        db.add_user("different", password).unwrap();
        assert!(db.add_user("sample", password).is_err());
        let app = app(db).unwrap().layer(middleware::from_fn(
            |mut req: Request, next: Next| async move {
                // Simulate the local TLS proxy's internal marker on a
                // distinct endpoint. No certificate exception in production.
                if req.headers().get("x-fake-https").is_some() {
                    req.headers_mut()
                        .insert("x-linkloom-scheme", "https".parse().unwrap());
                }
                next.run(req).await
            },
        ));
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .unwrap();
        let local = format!("http://{}", listener.local_addr().unwrap());
        let task = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        tokio::task::spawn_blocking(move || {
            let login = format!("{local}{BASE}/login");
            let raw: Agent = Agent::config_builder()
                .proxy(None)
                .http_status_as_error(false)
                .timeout_global(Some(Duration::from_secs(5)))
                .build()
                .into();
            let denied = raw.post(&login).send_empty().unwrap();
            assert_eq!(denied.status().as_u16(), 403);
            let browser = raw
                .post(&login)
                .header("origin", "https://example.test")
                .header("x-fake-https", "1")
                .send_empty()
                .unwrap();
            assert_eq!(browser.status().as_u16(), 403);
            let oversized = raw
                .post(&login)
                .header("content-type", "application/json")
                .header("x-fake-https", "1")
                .send("x".repeat(5000))
                .unwrap();
            assert!(!oversized.status().is_success());
            let mut client = Client::build(&local, true).unwrap();
            // Add a test-only middleware in the client to model HTTPS
            // termination without touching the platform's trust store.
            client.agent = Agent::config_builder()
                .proxy(None)
                .http_status_as_error(false)
                .timeout_global(Some(Duration::from_secs(6)))
                .middleware(
                    |mut request: ureq::http::Request<ureq::SendBody>,
                     next: ureq::middleware::MiddlewareNext| {
                        request
                            .headers_mut()
                            .insert("x-fake-https", "1".parse().unwrap());
                        next.handle(request)
                    },
                )
                .build()
                .into();
            assert!(client.login("sample", "wrong mock password").is_err());
            let old = client.login("sample", password).unwrap();
            assert_eq!(old.username(), "sample");
            assert!(old.expires_in_secs() <= SESSION_TTL);
            assert_eq!(client.whoami(&old).unwrap(), "sample");
            let current = client.login("sample", password).unwrap();
            let outsider = client.login("different", password).unwrap();
            let channel = "a".repeat(64);
            assert!(!client.match_pair(&old, channel.clone(), true).unwrap());
            assert!(client.match_pair(&old, channel.clone(), false).is_err());
            assert!(!client.match_pair(&outsider, channel.clone(), false).unwrap());
            assert!(!client.match_pair(&current, "b".repeat(64), false).unwrap());
            assert!(client.match_pair(&current, channel.clone(), false).unwrap());
            assert_eq!(client.whoami(&old).unwrap(), "sample");
            assert!(Client::new("https://other.example.test")
                .unwrap()
                .whoami(&current)
                .is_err());
            client.logout(&current).unwrap();
            client.logout(&current).unwrap();
            assert!(client.whoami(&current).is_err());
            assert!(!client.match_pair(&old, channel, true).unwrap());
            assert_eq!(client.whoami(&old).unwrap(), "sample");
            let current = client.login("sample", password).unwrap();
            let admin = Database::open(&path).unwrap();
            admin
                .reset_password("sample", "reset mock password")
                .unwrap();
            assert!(client.whoami(&current).is_err());
            assert!(client.whoami(&old).is_err());
            let current = client.login("sample", "reset mock password").unwrap();
            admin.set_active("sample", false).unwrap();
            assert!(client.whoami(&current).is_err());
            admin.set_active("sample", true).unwrap();
            assert!(client.whoami(&current).is_err());
        })
        .await
        .unwrap();
        task.abort();
    }
}
