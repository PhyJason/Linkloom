use crate::{files, files::Item};
use anyhow::{ensure, Context, Result};
use crossbeam_channel::Sender;
use serde::{Deserialize, Serialize};
#[cfg(windows)]
use std::fs;
use std::{
    path::PathBuf,
    sync::{atomic::AtomicBool, Arc, Mutex},
    time::{Instant, SystemTime, UNIX_EPOCH},
};

pub type Shared = Arc<Mutex<Model>>;

// Device IDs are local routing labels, not credentials or server accounts.
pub fn valid_id(id: &str) -> bool {
    id.len() == 9 && !id.starts_with('0') && id.bytes().all(|n| n.is_ascii_digit())
}
pub fn random_digits(count: u32) -> Result<String> {
    let start = 10u64.pow(count - 1);
    let random = getrandom::u64().map_err(|_| anyhow::anyhow!("系统随机源不可用"))?;
    Ok((start + random % (9 * start)).to_string())
}

#[cfg(windows)]
pub fn load_device_id(folder: &std::path::Path) -> Result<String> {
    let path = folder.join("device-id");
    if let Ok(v) = fs::read_to_string(&path) {
        if valid_id(v.trim()) {
            return Ok(v.trim().to_owned());
        }
    }
    let id = random_digits(9)?;
    fs::write(path, &id)?;
    Ok(id)
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Config {
    pub name: String,
    pub dir: PathBuf,
    pub visible: bool,
    #[serde(default = "always_encrypted", deserialize_with = "load_encryption")]
    pub encrypted: bool,
    #[serde(default = "default_side")]
    pub side: String,
    #[serde(default = "default_password")]
    pub password: String,
}
pub fn default_side() -> String {
    "right".into()
}
fn always_encrypted() -> bool {
    true
}
fn load_encryption<'de, D: serde::Deserializer<'de>>(decoder: D) -> Result<bool, D::Error> {
    let _ = bool::deserialize(decoder)?;
    Ok(true)
}
pub fn default_password() -> String {
    String::new()
}
pub fn usable_password(s: &str) -> bool {
    !s.trim().is_empty() && !s.trim().eq_ignore_ascii_case("admin") && valid_password(s)
}
pub fn valid_password(s: &str) -> bool {
    s.len() <= 64 && !s.chars().any(|c| c.is_control())
}
#[cfg(windows)]
pub fn valid_side(side: &str) -> bool {
    matches!(
        side,
        "left"
            | "right"
            | "top"
            | "bottom"
            | "top-left"
            | "top-right"
            | "bottom-left"
            | "bottom-right"
    )
}
#[cfg(windows)]
pub fn data_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("Linkloom")
}
#[cfg(windows)]
impl Config {
    pub fn load() -> Self {
        let mut s: Self = fs::read(data_dir().join("settings.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_else(|| Self {
                name: format!(
                    "小屿-{:04X}",
                    SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .unwrap_or_default()
                        .subsec_nanos()
                        & 65535
                ),
                dir: dirs::download_dir()
                    .unwrap_or_else(data_dir)
                    .join("Linkloom"),
                visible: true,
                encrypted: true,
                side: default_side(),
                password: default_password(),
            });
        if !valid_name(&s.name) {
            s.name = "我的电脑".into()
        }
        if !valid_side(&s.side) {
            s.side = default_side();
        }
        if !usable_password(&s.password) {
            s.password = default_password();
        }
        if !s.dir.is_absolute() {
            s.dir = data_dir().join("收件箱")
        }
        s
    }
    pub fn save(&self) -> Result<()> {
        fs::create_dir_all(data_dir())?;
        fs::write(
            data_dir().join("settings.json"),
            serde_json::to_vec_pretty(&self)?,
        )?;
        Ok(())
    }
}
pub fn valid_name(s: &str) -> bool {
    !s.is_empty()
        && s.trim() == s
        && s.chars().count() <= 24
        && s.chars()
            .all(|c| c.is_alphanumeric() || " ._-·".contains(c))
}
#[derive(Clone, Serialize)]
pub struct Peer {
    pub name: String,
    pub ip: String,
    pub route: String,
    #[serde(skip)]
    pub seen: Instant,
}
#[derive(Clone, Serialize)]
pub struct Nic {
    pub name: String,
    pub ip: String,
    pub route: String,
}
#[derive(Default, Serialize)]
pub struct Link {
    pub extra: crate::features::State,
    pub room: String,
    pub invite: String,
    pub encrypted: bool,
    pub mobile: bool,
    pub trusted: bool,
    pub phase: &'static str,
    pub addr: String,
    pub route: String,
    pub round_trip_ms: Option<u32>,
    pub peer: String,
    pub code: String,
    pub confirmed: bool,
    #[serde(skip)]
    pub sender: Option<Sender<Cmd>>,
    #[serde(skip)]
    pub cancel: Arc<AtomicBool>,
}

impl Link {
    pub fn quick_video(&self) -> bool {
        self.extra.caps.quick_video && self.route != "中继"
    }
}
#[derive(Debug)]
pub enum Cmd {
    Confirm,
    Extra(crate::features::Action),
    Send,
    #[cfg(windows)]
    SendDrop(Vec<PathBuf>),
    Reply(u32, bool),
    Cancel(u32),
    Request(String),
    #[cfg(windows)]
    Permit(u32, bool),
    #[cfg(windows)]
    Unattended(bool),
    #[cfg(windows)]
    Touch(u32, crate::wire::Gesture),
    #[cfg(windows)]
    Navigate(u32, crate::wire::Navigation),
    #[cfg(target_os = "android")]
    HostPermit(u32, bool, bool),
    Stop(u32),
    Clip(bool),
    #[cfg(windows)]
    ViewInput(u32, crate::input::InputEvent),
    #[cfg(windows)]
    Copied(u32, crate::clipboard::Content),
    #[cfg(target_os = "android")]
    Text(String),
    #[cfg(target_os = "android")]
    MobileEvent(u32, crate::input::InputEvent),
}
#[derive(Default, Serialize)]
pub struct Clip {
    #[serde(skip)]
    pub opted_out: bool,
    pub local: bool,
    pub remote: bool,
    pub enabled: bool,
    #[cfg(target_os = "android")]
    pub inbox: String,
    #[cfg(target_os = "android")]
    pub serial: u64,
}
#[derive(Serialize, Clone)]
pub struct Job {
    pub id: u32,
    pub items: Vec<Item>,
    // The Windows renderer receives counters separately, so progress alone
    // does not invalidate the structural snapshot. Android keeps its payload.
    #[cfg_attr(windows, serde(skip))]
    pub done: u64,
    pub total: u64,
    pub phase: &'static str,
    #[cfg_attr(windows, serde(skip))]
    pub index: usize,
    pub start: u64,
    pub clipboard: bool,
    #[serde(skip)]
    pub preserve_queue: bool,
}
impl Job {
    pub fn new(id: u32, items: Vec<Item>) -> Result<Self> {
        Ok(Self {
            id,
            total: files::validate(&items)?,
            items,
            done: 0,
            index: 0,
            phase: "wait",
            start: 0,
            clipboard: false,
            preserve_queue: false,
        })
    }
    pub fn start(&mut self) {
        self.phase = "active";
        self.start = now();
    }
}
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
#[derive(Serialize)]
pub struct Record {
    pub sent: bool,
    pub items: Vec<Item>,
    pub total: u64,
    pub peer: String,
    pub when: u64,
    pub result: String,
}
#[derive(Serialize)]
pub struct Sharing {
    pub id: u32,
    pub phase: &'static str,
    pub side: String,
    pub touch: bool,
}

#[cfg(all(test, windows, target_env = "msvc"))]
#[derive(Default)]
pub struct H264TestHooks {
    pub reject_offer: AtomicBool,
    pub request_keyframe: AtomicBool,
    pub pli_received: std::sync::atomic::AtomicU32,
    pub frames_decoded: std::sync::atomic::AtomicU32,
    pub fallback_count: std::sync::atomic::AtomicU32,
}

#[derive(Serialize)]
pub struct Model {
    #[serde(skip)]
    pub frame: Option<crate::video::Frame>,
    #[cfg(windows)]
    #[serde(skip)]
    pub frame_tag: Option<blake3::Hash>,
    #[cfg(windows)]
    #[serde(skip)]
    pub frame_cursor: Option<(u16, u16)>,
    #[cfg(windows)]
    #[serde(skip)]
    pub last_cursor: (u16, u16),
    #[cfg(windows)]
    #[serde(skip)]
    pub frame_wake: Option<Arc<crate::video::FrameWake>>,
    #[cfg(all(test, windows, target_env = "msvc"))]
    #[serde(skip)]
    pub h264_test_hooks: H264TestHooks,
    #[cfg(any(test, target_os = "android"))]
    #[serde(skip)]
    pub gesture: Option<(Instant, crate::wire::PhoneInput)>,
    #[cfg(target_os = "android")]
    pub exports: Vec<PathBuf>,
    #[serde(skip)]
    pub stopped: bool,
    pub mini: bool,
    pub clip: Clip,
    #[serde(skip)]
    pub last_files: Vec<PathBuf>,
    #[serde(skip)]
    #[cfg(all(windows, not(test)))]
    pub ignore_sequence: u32,
    #[serde(skip)]
    pub clip_epoch: u32,
    pub config: Config,
    pub account: crate::account::State,
    pub book: crate::address_book::Book,
    #[cfg(windows)]
    pub book_busy: bool,
    #[cfg(windows)]
    #[serde(skip)]
    pub last_wake: Option<Instant>,
    pub udp_stun: Option<std::net::SocketAddrV4>,
    pub rtc_enabled: bool,
    #[cfg(windows)]
    pub unattended_seconds: u16,
    #[cfg(windows)]
    pub screen_selection: String,
    #[cfg(windows)]
    pub screens: Vec<crate::screen::MonitorChoice>,
    pub device_id: String,
    pub last_error: String,
    #[cfg(windows)]
    pub net_report: String,
    #[cfg(windows)]
    pub net_candidates: Vec<crate::firewall::NetworkCandidate>,
    #[cfg(windows)]
    pub net_busy: bool,
    #[cfg(windows)]
    pub autostart: bool,
    #[cfg(windows)]
    pub update: crate::update::State,
    #[cfg(windows)]
    #[serde(skip)]
    pub listening: (bool, bool),
    #[serde(skip)]
    pub network_epoch: u64,
    #[cfg(windows)]
    #[serde(skip)]
    pub network_applied: u64,
    pub nics: Vec<Nic>,
    pub peers: Vec<Peer>,
    pub listen_error: String,
    pub discovery_error: String,
    pub sid: u32,
    pub link: Link,
    pub queue: Vec<Item>,
    pub outgoing: Option<Job>,
    pub incoming: Option<Job>,
    pub sharing: Option<Sharing>,
    pub history: Vec<Record>,
    pub note: (u64, String),
    pub packing: bool,
    #[serde(skip)]
    pub paths: Vec<PathBuf>,
    #[serde(skip)]
    pub packs: Vec<tempfile::TempDir>,
    #[serde(skip)]
    pub pack_stop: Arc<AtomicBool>,
}
impl Model {
    pub fn new(config: Config) -> Shared {
        Arc::new(Mutex::new(Self {
            frame: None,
            #[cfg(windows)]
            frame_tag: None,
            #[cfg(windows)]
            frame_cursor: None,
            #[cfg(windows)]
            last_cursor: (0, 0),
            #[cfg(windows)]
            frame_wake: None,
            #[cfg(all(test, windows, target_env = "msvc"))]
            h264_test_hooks: H264TestHooks::default(),
            #[cfg(any(test, target_os = "android"))]
            gesture: None,
            #[cfg(target_os = "android")]
            exports: vec![],
            stopped: false,
            mini: false,
            clip: Clip::default(),
            last_files: vec![],
            #[cfg(all(windows, not(test)))]
            ignore_sequence: 0,
            clip_epoch: 0,
            config,
            account: Default::default(),
            book: Default::default(),
            #[cfg(windows)]
            book_busy: false,
            #[cfg(windows)]
            last_wake: None,
            udp_stun: None,
            rtc_enabled: false,
            #[cfg(windows)]
            unattended_seconds: 0,
            #[cfg(windows)]
            screen_selection: String::new(),
            #[cfg(windows)]
            screens: Vec::new(),
            device_id: String::new(),
            last_error: String::new(),
            #[cfg(windows)]
            net_report: String::new(),
            #[cfg(windows)]
            net_candidates: Vec::new(),
            #[cfg(windows)]
            net_busy: false,
            #[cfg(windows)]
            autostart: false,
            #[cfg(windows)]
            update: Default::default(),
            #[cfg(windows)]
            listening: (false, false),
            network_epoch: 0,
            #[cfg(windows)]
            network_applied: 0,
            nics: vec![],
            peers: vec![],
            listen_error: String::new(),
            discovery_error: String::new(),
            sid: 0,
            link: Link::default(),
            queue: vec![],
            outgoing: None,
            incoming: None,
            sharing: None,
            history: vec![],
            note: (0, String::new()),
            packing: false,
            paths: vec![],
            packs: vec![],
            pack_stop: Arc::default(),
        }))
    }
    pub(crate) fn clear_frame(&mut self) {
        self.frame = None;
        #[cfg(windows)]
        {
            self.frame_tag = None;
            self.frame_cursor = None;
            self.last_cursor = (0, 0);
        }
    }
    pub fn note(&mut self, s: impl Into<String>) {
        self.note = (self.note.0 + 1, s.into());
    }
    pub fn stage(&mut self, paths: Vec<PathBuf>) -> Result<()> {
        ensure!(self.outgoing.is_none(), "请先完成正在发送的任务");
        ensure!(self.link.extra.published == 0, "请先撤回共享文件列表");
        let mut next = self.paths.clone();
        for p in paths {
            if !next.contains(&p) {
                next.push(p);
            }
        }
        self.queue = files::describe(&next)?;
        self.paths = next;
        Ok(())
    }
    pub fn clear(&mut self) {
        self.paths.clear();
        self.queue.clear();
        self.packs.clear();
    }
    pub fn finalize(&mut self, sent: bool, result: &str) {
        let Some(job) = (if sent {
            self.outgoing.take()
        } else {
            self.incoming.take()
        }) else {
            return;
        };
        let ok = result == "完成";
        if sent && ok && !job.clipboard && !job.preserve_queue {
            self.clear();
        }
        self.note(if ok {
            if sent {
                "对方已接收并校验文件"
            } else {
                "文件已保存到接收目录"
            }
        } else {
            result
        });
        self.history.insert(
            0,
            Record {
                sent,
                items: job.items,
                total: job.total,
                peer: self.link.peer.clone(),
                when: now(),
                result: result.into(),
            },
        );
        self.history.truncate(50);
    }
    pub fn command(&self, cmd: Cmd) -> Result<()> {
        self.link
            .sender
            .as_ref()
            .context("请先连接另一台电脑")?
            .try_send(cmd)
            .context("连接繁忙，请重试")?;
        Ok(())
    }
}
