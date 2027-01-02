use serde::{Deserialize, Serialize};

pub const BASE: &str = "/linkloom-account/v1";
pub const MAX_BODY: usize = 4096;
pub const SESSION_TTL: u64 = 8 * 60 * 60;

pub fn valid_username(name: &str) -> bool {
    (3..=32).contains(&name.len())
        && name.as_bytes()[0].is_ascii_alphanumeric()
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b".-_".contains(&b))
}

pub fn valid_password(password: &str) -> bool {
    password.len() <= 256
        && password.chars().count() >= 12
        && !password.chars().any(char::is_control)
}

pub fn valid_token(token: &str) -> bool {
    token.len() == 64 && token.bytes().all(|b| b.is_ascii_hexdigit())
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Login<P> {
    pub username: String,
    pub password: P,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignedIn {
    pub username: String,
    pub token: String,
    pub expires_in: u64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Me {
    pub username: String,
}

/// Digest of the established device-channel transcript, never its short UI code.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PairCheck {
    pub channel: String,
    pub dial: bool,
}
