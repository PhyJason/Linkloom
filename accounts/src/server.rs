use crate::protocol::*;
use anyhow::{bail, ensure, Context, Result};
use argon2::{
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Algorithm, Argon2, Params, Version,
};
use axum::{
    extract::{DefaultBodyLimit, Request, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fmt::Write,
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::Semaphore;

const PAIR_TTL: Duration = Duration::from_secs(12);
const MAX_PAIRS: usize = 256;

struct PairRecord {
    since: Instant,
    roles: [Option<TokenId>; 2],
}
use zeroize::Zeroizing;

const MINUTE: Duration = Duration::from_secs(60);
const MAX_SESSIONS: usize = 512;
const MAX_SESSIONS_PER_ACCOUNT: usize = 8;
type TokenId = [u8; 32];

pub struct Database(Mutex<Connection>);

struct User {
    phc: String,
    active: bool,
    generation: i64,
}

impl Database {
    /// Initialize the database from a local administrator process. Run it
    /// in a directory protected by the OS for the account service.
    pub fn init(path: &Path) -> Result<Self> {
        let connection = Connection::open(path).context("无法访问账号数据库")?;
        connection.busy_timeout(Duration::from_secs(2))?;
        connection.execute_batch(
            "CREATE TABLE IF NOT EXISTS account (
                name TEXT PRIMARY KEY,
                phc TEXT NOT NULL,
                active INTEGER NOT NULL DEFAULT 1 CHECK(active IN (0,1)),
                generation INTEGER NOT NULL DEFAULT 0 CHECK(generation >= 0)
             ) STRICT;",
        )?;
        Ok(Self(Mutex::new(connection)))
    }

    pub fn open(path: &Path) -> Result<Self> {
        // No silently created database when the server starts in the wrong
        // directory. Busy timeout also bounds admin/serve synchronization.
        let connection = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)
            .context("找不到已初始化的账号数据库")?;
        connection.busy_timeout(Duration::from_secs(2))?;
        connection.prepare("SELECT name,phc,active,generation FROM account LIMIT 1")?;
        Ok(Self(Mutex::new(connection)))
    }

    pub fn add_user(&self, user: &str, password: &str) -> Result<()> {
        check_input(user, password)?;
        let phc = hash_password(password)?;
        let n = self.0.lock().unwrap().execute(
            "INSERT INTO account (name,phc) VALUES (?1,?2) ON CONFLICT(name) DO NOTHING",
            params![user, phc],
        )?;
        ensure!(n == 1, "账号已存在");
        Ok(())
    }

    pub fn reset_password(&self, user: &str, password: &str) -> Result<()> {
        check_input(user, password)?;
        let phc = hash_password(password)?;
        let n = self.0.lock().unwrap().execute(
            "UPDATE account SET phc=?2,generation=generation+1 WHERE name=?1",
            params![user, phc],
        )?;
        ensure!(n == 1, "账号不存在");
        Ok(())
    }

    pub fn set_active(&self, user: &str, active: bool) -> Result<()> {
        ensure!(valid_username(user), "账号格式不符");
        let n = self.0.lock().unwrap().execute(
            "UPDATE account SET active=?2,generation=generation+1 WHERE name=?1",
            params![user, active],
        )?;
        ensure!(n == 1, "账号不存在");
        Ok(())
    }

    fn user(&self, name: &str) -> Result<Option<User>> {
        Ok(self
            .0
            .lock()
            .unwrap()
            .query_row(
                "SELECT phc,active,generation FROM account WHERE name=?1",
                [name],
                |r| {
                    Ok(User {
                        phc: r.get(0)?,
                        active: r.get(1)?,
                        generation: r.get(2)?,
                    })
                },
            )
            .optional()?)
    }

    fn active(&self, name: &str, generation: i64) -> bool {
        self.0
            .lock()
            .unwrap()
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM account WHERE name=?1 AND generation=?2 AND active=1)",
                params![name, generation],
                |r| r.get(0),
            )
            .unwrap_or(false)
    }
}

fn check_input(user: &str, password: &str) -> Result<()> {
    ensure!(
        valid_username(user),
        "账号格式为 3–32 位小写字母、数字、点、连字符或下划线"
    );
    ensure!(
        valid_password(password),
        "密码至少 12 个字符、UTF-8 编码最多 256 字节且不能含控制字符"
    );
    Ok(())
}

fn argon() -> Argon2<'static> {
    Argon2::new(
        Algorithm::Argon2id,
        Version::V0x13,
        Params::new(19456, 2, 1, None).unwrap(),
    )
}

fn hash_password(password: &str) -> Result<String> {
    let mut salt = [0u8; 16];
    getrandom::fill(&mut salt).map_err(|_| anyhow::anyhow!("系统随机源不可用"))?;
    let salt = SaltString::encode_b64(&salt).map_err(|_| anyhow::anyhow!("会话初始化失败"))?;
    let result = argon()
        .hash_password(password.as_bytes(), &salt)
        .map_err(|_| anyhow::anyhow!("无法生成密码验证值"))?;
    Ok(result.to_string())
}

fn check_password(phc: &str, password: &str) -> bool {
    PasswordHash::new(phc)
        .ok()
        .is_some_and(|hash| argon().verify_password(password.as_bytes(), &hash).is_ok())
}

fn mint_token() -> Result<Zeroizing<String>> {
    let mut bytes = Zeroizing::new([0u8; 32]);
    getrandom::fill(&mut *bytes).map_err(|_| anyhow::anyhow!("系统随机源不可用"))?;
    let mut token = Zeroizing::new(String::with_capacity(64));
    for b in bytes.iter() {
        write!(token, "{b:02x}")?;
    }
    Ok(token)
}

#[derive(Clone)]
struct ActiveSession {
    username: String,
    generation: i64,
    until: Instant,
}

struct Budget {
    since: Instant,
    uses: u8,
    per_user: HashMap<String, u8>,
}

impl Budget {
    fn try_login(&mut self, username: &str, now: Instant) -> bool {
        if now.duration_since(self.since) >= MINUTE {
            self.since = now;
            self.uses = 0;
            self.per_user.clear();
        }
        if self.uses >= 60 {
            return false;
        }
        self.uses += 1;
        let count = self.per_user.entry(username.to_owned()).or_default();
        if *count >= 6 {
            return false;
        }
        *count += 1;
        true
    }
}

struct StateInner {
    db: Database,
    fake_phc: String,
    slots: Arc<Semaphore>,
    db_slots: Arc<Semaphore>,
    budget: Mutex<Budget>,
    sessions: Mutex<HashMap<TokenId, ActiveSession>>,
    pairs: Mutex<HashMap<(String, String), PairRecord>>,
}

pub fn app(db: Database) -> Result<Router> {
    let dummy = mint_token()?;
    let state = Arc::new(StateInner {
        db,
        fake_phc: hash_password(&dummy)?,
        slots: Arc::new(Semaphore::new(2)),
        db_slots: Arc::new(Semaphore::new(4)),
        budget: Mutex::new(Budget {
            since: Instant::now(),
            uses: 0,
            per_user: HashMap::new(),
        }),
        sessions: Mutex::new(HashMap::new()),
        pairs: Mutex::new(HashMap::new()),
    });
    Ok(Router::new()
        .route(&format!("{BASE}/login"), post(login))
        .route(&format!("{BASE}/me"), get(me))
        .route(&format!("{BASE}/pair"), post(pair))
        .route(&format!("{BASE}/logout"), post(logout))
        .layer(DefaultBodyLimit::max(MAX_BODY))
        .layer(middleware::from_fn(front_door))
        .with_state(state))
}

async fn front_door(req: Request, next: Next) -> Response {
    // Bind this listener ONLY on loopback; the TLS proxy must overwrite this
    // fixed marker. It is not an authentication secret. Browsers are not
    // clients (no cookies, CORS, HTML, or use of Origin/X-Forwarded-For).
    let trusted_proxy = req
        .headers()
        .get("x-linkloom-scheme")
        .is_some_and(|v| v.as_bytes() == b"https");
    let mut res = if !trusted_proxy
        || req.headers().contains_key(header::ORIGIN)
        || req.headers().contains_key("sec-fetch-site")
        || req.uri().query().is_some()
    {
        StatusCode::FORBIDDEN.into_response()
    } else {
        match tokio::time::timeout(Duration::from_secs(8), next.run(req)).await {
            Ok(res) => res,
            Err(_) => StatusCode::REQUEST_TIMEOUT.into_response(),
        }
    };
    res.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    res.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    res
}

async fn login(
    State(state): State<Arc<StateInner>>,
    body: Result<Json<Login<String>>, axum::extract::rejection::JsonRejection>,
) -> Response {
    // Do not let JSON deserialization failures echo request text.
    let Ok(Json(Login { username, password })) = body else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let password = Zeroizing::new(password);
    if !valid_username(&username) || !valid_password(&password) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Ok(slot) = state.slots.clone().try_acquire_owned() else {
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    };
    if !state
        .budget
        .lock()
        .unwrap()
        .try_login(&username, Instant::now())
    {
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    }
    match tokio::task::spawn_blocking(move || {
        let _slot = slot;
        authorize(&state, username, password)
    })
    .await
    {
        Ok(Ok(response)) => response,
        Ok(Err(_)) | Err(_) => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

fn authorize(
    state: &StateInner,
    username: String,
    password: Zeroizing<String>,
) -> Result<Response> {
    let user = state.db.user(&username)?;
    let matched = check_password(
        user.as_ref()
            .filter(|u| u.active)
            .map_or(&state.fake_phc, |u| &u.phc),
        &password,
    );
    let Some(user) = user.filter(|u| matched && u.active) else {
        return Ok(StatusCode::UNAUTHORIZED.into_response());
    };
    if !state.db.active(&username, user.generation) {
        return Ok(StatusCode::UNAUTHORIZED.into_response());
    }
    let now = Instant::now();
    let token = mint_token()?;
    let mut sessions = state.sessions.lock().unwrap();
    sessions.retain(|_, session| session.until > now);
    let mut own_sessions: Vec<_> = sessions
        .iter()
        .filter(|(_, session)| session.username == username)
        .map(|(id, session)| (*id, session.until))
        .collect();
    if own_sessions.len() >= MAX_SESSIONS_PER_ACCOUNT {
        own_sessions.sort_unstable_by_key(|(_, until)| *until);
        sessions.remove(&own_sessions[0].0);
    }
    if sessions.len() >= MAX_SESSIONS {
        return Ok(StatusCode::TOO_MANY_REQUESTS.into_response());
    }
    sessions.insert(
        Sha256::digest(token.as_bytes()).into(),
        ActiveSession {
            username: username.clone(),
            generation: user.generation,
            until: now + Duration::from_secs(SESSION_TTL),
        },
    );
    let signed_in = SignedIn {
        username,
        token: token.to_string(),
        expires_in: SESSION_TTL,
    };
    Ok(Json(signed_in).into_response())
}

fn token_id(headers: &HeaderMap) -> Option<TokenId> {
    let value = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let token = value.strip_prefix("Bearer ")?;
    valid_token(token).then(|| Sha256::digest(token.as_bytes()).into())
}

async fn me(State(state): State<Arc<StateInner>>, headers: HeaderMap) -> Response {
    let Some(id) = token_id(&headers) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let session = state
        .sessions
        .lock()
        .unwrap()
        .get(&id)
        .filter(|s| s.until > Instant::now())
        .cloned();
    let Some(session) = session else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let Ok(slot) = state.db_slots.clone().try_acquire_owned() else {
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    };
    match tokio::task::spawn_blocking(move || {
        let _slot = slot;
        state
            .db
            .active(&session.username, session.generation)
            .then_some(session.username)
    })
    .await
    {
        Ok(Some(username)) => Json(Me { username }).into_response(),
        Ok(None) => StatusCode::UNAUTHORIZED.into_response(),
        Err(_) => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

async fn pair(
    State(state): State<Arc<StateInner>>,
    headers: HeaderMap,
    body: Result<Json<PairCheck>, axum::extract::rejection::JsonRejection>,
) -> StatusCode {
    let (Some(id), Ok(Json(body))) = (token_id(&headers), body) else {
        return StatusCode::BAD_REQUEST;
    };
    if !valid_token(&body.channel) {
        return StatusCode::BAD_REQUEST;
    }
    let Some(session) = state.sessions.lock().unwrap().get(&id).cloned() else {
        return StatusCode::UNAUTHORIZED;
    };
    let Ok(slot) = state.db_slots.clone().try_acquire_owned() else {
        return StatusCode::TOO_MANY_REQUESTS;
    };
    let Ok(active) = tokio::task::spawn_blocking({
        let state = state.clone();
        let username = session.username.clone();
        move || {
            let _slot = slot;
            state.db.active(&username, session.generation)
        }
    }).await else {
        return StatusCode::SERVICE_UNAVAILABLE;
    };
    let now = Instant::now();
    let sessions = state.sessions.lock().unwrap();
    if !active || !sessions.get(&id).is_some_and(|s| s.until > now) {
        return StatusCode::UNAUTHORIZED;
    }
    let mut pairs = state.pairs.lock().unwrap();
    pairs.retain(|_, entry| now.duration_since(entry.since) < PAIR_TTL);
    let key = (session.username.clone(), body.channel);
    if !pairs.contains_key(&key) && pairs.len() >= MAX_PAIRS {
        return StatusCode::TOO_MANY_REQUESTS;
    }
    let entry = pairs.entry(key).or_insert_with(|| PairRecord { since: now, roles: [None; 2] });
    let role = usize::from(body.dial);
    let other = entry.roles[1-role];
    if other == Some(id) {
        return StatusCode::FORBIDDEN;
    }
    entry.roles[role] = Some(id);
    if other.and_then(|token| sessions.get(&token))
        .is_some_and(|s| s.until > now && s.username == session.username && s.generation == session.generation)
    {
        StatusCode::NO_CONTENT
    } else {
        StatusCode::ACCEPTED
    }
}

async fn logout(State(state): State<Arc<StateInner>>, headers: HeaderMap) -> StatusCode {
    if let Some(id) = token_id(&headers) {
        state.sessions.lock().unwrap().remove(&id);
    }
    // Idempotent (unknown, expired and already revoked tokens do not create
    // a remotely visible distinction).
    StatusCode::NO_CONTENT
}

pub async fn serve_loopback(port: u16, db: Database) -> Result<()> {
    if port == 0 {
        bail!("端口必须在 1–65535 之间");
    }
    let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port)).await?;
    eprintln!("账号服务仅监听 http://127.0.0.1:{port}；对外访问必须经 HTTPS 反向代理");
    axum::serve(listener, app(db)?).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_are_bounded_and_reset() {
        let now = Instant::now();
        let mut budget = Budget {
            since: now,
            uses: 0,
            per_user: HashMap::new(),
        };
        for _ in 0..6 {
            assert!(budget.try_login("demo", now));
        }
        assert!(!budget.try_login("demo", now));
        for n in 7..60 {
            assert!(budget.try_login(&n.to_string(), now));
        }
        assert!(!budget.try_login("other", now));
        assert!(budget.try_login("demo", now + MINUTE));
        assert_eq!(budget.per_user.len(), 1);
    }

    #[test]
    fn passwords_have_random_argon2id_salt() {
        let a = hash_password("fake test password").unwrap();
        let b = hash_password("fake test password").unwrap();
        assert_ne!(a, b);
        assert!(a.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"));
        assert!(check_password(&a, "fake test password"));
        assert!(!check_password(&a, "some wrong password"));
    }
}
