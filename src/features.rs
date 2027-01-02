//! Per-pairing extensions, never part of settings or transfer history.
//! Only names, sizes, generation IDs and indexes travel in the file browser.
//! No request contains a filesystem path or grants permission to send bytes.
use crate::{
    files::{self, Item},
    model::{Cmd, Model, Shared},
    input::InputEvent,
    video::{Bitrate, FrameRate, PictureMode, Quality, Resolution},
    wire::{Msg, Wire},
};
use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::{collections::VecDeque, path::PathBuf};

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Capabilities {
    pub chat: bool,
    pub shelf: bool,
    pub desktop: bool,
    pub viewer: bool,
    pub frame_pulse: bool,
    pub quick_video: bool,
    pub frame_rate: bool,
    pub extended_frame_rate: bool,
    pub custom_frame_rate: bool,
    pub video_bitrate: bool,
    pub picture_mode: bool,
    pub resolution: bool,
    pub latency_probe: bool,
    pub audio: bool,
    pub h264_video: bool,
}

impl Capabilities {
    pub fn local(encrypted: bool) -> Self {
        Self {
            chat: true,
            shelf: encrypted,
            desktop: cfg!(windows),
            viewer: true,
            frame_pulse: true,
            quick_video: true,
            frame_rate: true,
            extended_frame_rate: true,
            custom_frame_rate: true,
            video_bitrate: true,
            picture_mode: true,
            resolution: true,
            latency_probe: true,
            audio: cfg!(windows) && encrypted,
            h264_video: cfg!(all(windows, target_env = "msvc")) && encrypted,
        }
    }
}

#[derive(Serialize)]
pub struct Line {
    pub mine: bool,
    pub text: String,
}

#[derive(Serialize, Clone, Copy)]
pub struct Pick {
    pub id: u32,
    pub slot: u16,
}

#[derive(Serialize, Default)]
pub struct View {
    pub quality: Quality,
    pub frame_rate: FrameRate,
    pub bitrate: Bitrate,
    pub picture_mode: PictureMode,
    pub resolution: Resolution,
    pub displays: Vec<String>,
    pub current: u8,
    pub requested: String,
    pub audio_allowed: bool,
    pub audio_requested: bool,
    pub audio_active: bool,
}

#[derive(Serialize, Default)]
pub struct State {
    pub caps: Capabilities,
    pub messages: VecDeque<Line>,
    pub published: u32,
    pub remote_id: u32,
    pub remote: Vec<Item>,
    pub pick: Option<Pick>,
    pub waiting: u32,
    pub view: View,
}

#[derive(Debug)]
pub enum Action {
    Chat(String),
    Publish(bool),
    Fetch(u32, u16),
    AnswerFetch(u32, bool),
    Quality(u32, Quality),
    FrameRate(u32, FrameRate),
    Bitrate(u32, Bitrate),
    PictureMode(u32, PictureMode),
    Resolution(u32, Resolution),
    Switch(u32, u8),
    #[cfg(windows)]
    AudioConsent(u32, bool),
    #[cfg(windows)]
    AudioPlayback(u32, bool),
}

fn valid_line(text: &str) -> bool {
    !text.trim().is_empty() && text.len() <= 1024 &&
        !text.chars().any(|c| c.is_control() || matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
}

pub fn action(m: &Model, op: &str, id: u32, value: String, ok: bool) -> Result<()> {
    ensure!(m.link.phase == "ready" && !m.stopped && !m.mini, "请先完成配对并展开主窗口");
    let a = match op {
        "chat" => {
            ensure!(valid_line(&value), "仅支持 1–1024 字节的单行消息");
            Action::Chat(value)
        }
        "publish" => Action::Publish(ok),
        "fetch" => Action::Fetch(id, value.parse()?),
        "answerFetch" => Action::AnswerFetch(id, ok),
        "quality" => Action::Quality(id, match value.as_str() {
            "saver" => Quality::Saver,
            "balanced" => Quality::Balanced,
            "sharp" => Quality::Sharp,
            _ => bail!("不支持的画质"),
        }),
        "frameRate" => Action::FrameRate(
            id,
            FrameRate::try_from(value).map_err(|_| anyhow::anyhow!("帧率上限须为 1–120 的整数或自动"))?,
        ),
        "bitrate" => {
            let rate = if value == "auto" { 0 } else { value.parse::<u32>()? };
            Action::Bitrate(id, Bitrate::try_from(rate).map_err(|_| anyhow::anyhow!("码率上限为 1000–50000 kbps 或自动"))?)
        }
        "pictureMode" => Action::PictureMode(
            id,
            serde_json::from_value(serde_json::Value::String(value)).context("不支持的画面模式")?,
        ),
        "resolution" => Action::Resolution(
            id,
            serde_json::from_value(serde_json::Value::String(value)).context("不支持的分辨率")?,
        ),
        "switchDisplay" => Action::Switch(id, value.parse()?),
        #[cfg(windows)]
        "audioConsent" => Action::AudioConsent(id, ok),
        #[cfg(windows)]
        "audioPlayback" => Action::AudioPlayback(id, ok),
        _ => bail!("不支持的会话操作"),
    };
    m.command(Cmd::Extra(a))
}

pub fn viewer(m: &Model, id: u32) -> bool {
    !m.mini && m.link.extra.caps.desktop && m.sharing.as_ref()
        .is_some_and(|k| k.id == id && k.phase == "sending" && k.side == "view")
}

fn frame_rate_viewer(m: &Model, id: u32) -> bool {
    !m.mini && m.link.extra.caps.frame_rate && m.sharing.as_ref().is_some_and(|s| {
        s.id == id && s.phase == "sending" && matches!(s.side.as_str(), "view" | "phone")
    })
}

pub fn desktop_input_allowed(m: &Model, event: &InputEvent) -> bool {
    let snapshot = m.link.extra.caps.picture_mode
        && m.link.extra.view.picture_mode == PictureMode::Snapshot;
    match event {
        InputEvent::Click { .. } => snapshot,
        InputEvent::Point { .. } | InputEvent::Mouse { .. } => !snapshot,
        _ => true,
    }
}

pub fn frame_rate_host(m: &Model, id: u32, side: &str, rate: FrameRate) -> bool {
    !m.stopped && m.link.phase == "ready" && m.link.extra.caps.frame_rate
        && rate.supported(m.link.extra.caps.custom_frame_rate, m.link.extra.caps.extended_frame_rate)
        && m.sharing.as_ref().is_some_and(|s| {
            s.id == id && s.phase == "receiving" && s.side == side
        })
}

impl State {
    fn push(&mut self, mine: bool, text: String) {
        if self.messages.len() == 32 {
            self.messages.pop_front();
        }
        self.messages.push_back(Line { mine, text });
    }

    pub fn receive_chat(&mut self, text: String) -> Result<()> {
        ensure!(self.caps.chat && valid_line(&text), "会话消息无效");
        self.push(false, text);
        Ok(())
    }

    pub fn receive_shelf(&mut self, id: u32, items: Vec<Item>) -> Result<()> {
        ensure!(self.caps.shelf && (id == 0) == items.is_empty(), "未授权的文件列表");
        if id != 0 {
            files::validate(&items)?;
        }
        self.remote_id = id;
        self.remote = items;
        self.waiting = 0;
        Ok(())
    }
}

fn can_publish(m: &Model) -> bool {
    #[cfg(windows)]
    if m.unattended_seconds > 0 { return false; }
    m.link.encrypted && m.link.extra.caps.shelf && m.sharing.is_none() && !m.mini
        && !m.stopped && !m.packing && m.outgoing.is_none()
}

pub fn incoming_fetch(app: &Shared, w: &Wire, id: u32, generation: u32, slot: u16) -> Result<()> {
    let mut m = app.lock().unwrap();
    if !can_publish(&m) || generation == 0 || generation != m.link.extra.published
        || m.link.extra.pick.is_some() || usize::from(slot) >= m.queue.len()
    {
        return w.send(Msg::FetchResult(id, false));
    }
    m.link.extra.pick = Some(Pick { id, slot });
    m.note("对方申请取件，请在文件互传中确认");
    Ok(())
}

// Only a local confirmation can select a path. Queue mutations are locked
// until the snapshot is withdrawn, including while a request is outstanding.
pub fn command(app: &Shared, w: &Wire, id: u32, a: Action) -> Result<Option<(Item, PathBuf)>> {
    let mut m = app.lock().unwrap();
    if m.stopped || m.link.phase != "ready" {
        return Ok(None);
    }
    match a {
        Action::Chat(text) if m.link.extra.caps.chat && valid_line(&text) => {
            w.send(Msg::Chat(text.clone()))?;
            m.link.extra.push(true, text);
        }
        Action::Publish(true) if can_publish(&m) && m.link.extra.published == 0 && !m.queue.is_empty() => {
            w.send(Msg::Shelf(id, m.queue.clone()))?;
            m.link.extra.published = id;
            m.note("已共享列表，发送每个文件前仍需确认");
        }
        Action::Publish(false) if m.link.extra.published != 0 => {
            if let Some(pick) = m.link.extra.pick.take() {
                w.send(Msg::FetchResult(pick.id, false))?;
            }
            w.send(Msg::Shelf(0, Vec::new()))?;
            m.link.extra.published = 0;
            m.note("已撤回列表；已开始的传输请单独取消");
        }
        Action::Fetch(generation, slot) if m.link.extra.caps.shelf && generation != 0
            && generation == m.link.extra.remote_id && m.link.extra.waiting == 0
            && usize::from(slot) < m.link.extra.remote.len() && m.incoming.is_none() => {
            w.send(Msg::Fetch(id, generation, slot))?;
            m.link.extra.waiting = id;
        }
        Action::AnswerFetch(request, yes) => {
            let Some(pick) = m.link.extra.pick.filter(|p| p.id == request) else {return Ok(None)};
            m.link.extra.pick = None;
            let approved = yes && can_publish(&m) && m.link.extra.published != 0;
            w.send(Msg::FetchResult(request, approved))?;
            if approved {
                let slot = usize::from(pick.slot);
                let item = m.queue.get(slot).context("共享列表已更改")?.clone();
                let path = m.paths.get(slot).context("共享文件已移除")?.clone();
                let mut job = crate::model::Job::new(id, vec![item.clone()])?;
                job.preserve_queue = true;
                m.outgoing = Some(job);
                return Ok(Some((item, path)));
            }
        }
        Action::Quality(i, quality) if viewer(&m, i) => {
            w.send(Msg::Quality(i, quality))?;
            m.link.extra.view.quality = quality;
        }
        Action::FrameRate(i, rate)
            if frame_rate_viewer(&m, i) && rate.supported(m.link.extra.caps.custom_frame_rate, m.link.extra.caps.extended_frame_rate) =>
        {
            w.send(Msg::FrameRate(i, rate))?;
            m.link.extra.view.frame_rate = rate;
        }
        Action::Bitrate(i, rate) if viewer(&m, i) && m.link.extra.caps.video_bitrate => {
            w.send(Msg::Bitrate(i, rate))?;
            m.link.extra.view.bitrate = rate;
        }
        Action::Resolution(i, resolution) if viewer(&m, i) && m.link.extra.caps.resolution => {
            w.send(Msg::Resolution(i, resolution))?;
            m.link.extra.view.resolution = resolution;
        }
        Action::PictureMode(i, mode) if viewer(&m, i) && m.link.extra.caps.picture_mode => {
            w.send(Msg::Event(i, InputEvent::Release))?;
            w.send(Msg::PictureMode(i, mode))?;
            m.link.extra.view.picture_mode = mode;
        }
        _ => m.note("会话已更换、功能未启用或已有任务进行中"),
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn older_capability_messages_do_not_enable_frame_rate() {
        let old: Capabilities =
            serde_json::from_str(r#"{"viewer":true,"desktop":true,"quick_video":true}"#).unwrap();
        assert!(old.quick_video && old.viewer);
        assert!(!old.frame_rate && !old.custom_frame_rate && !old.resolution && !old.h264_video);
        assert!(Capabilities::local(false).frame_rate);
        #[cfg(all(windows, target_env = "msvc"))]
        assert!(Capabilities::local(true).h264_video && !Capabilities::local(false).h264_video);
    }

    #[test]
    fn chat_is_bounded_and_shared_only_after_negotiation() {
        let mut s = State::default();
        assert!(s.receive_chat("hi".into()).is_err());
        s.caps.chat = true;
        for text in [" \t", "line\n2", "\u{202e}exe.txt", &"你".repeat(342)] {
            assert!(s.receive_chat(text.to_owned()).is_err());
        }
        for n in 0..40 {
            s.receive_chat(n.to_string()).unwrap();
        }
        assert_eq!(s.messages.len(), 32);
        assert_eq!(s.messages[0].text, "8");
    }
    #[test]
    fn shelf_never_interprets_remote_paths() {
        let mut s = State::default();
        s.caps.shelf = true;
        assert!(s.receive_shelf(0, vec![Item{name:"x".into(),size:6}]).is_err());
        for name in ["..", "../log.txt", "C:\\temp", "NUL", "evil.exe\u{202e}"] {
            assert!(s.receive_shelf(3, vec![Item{name:name.into(),size:1}]).is_err());
        }
        assert_eq!(s.remote_id, 0);
    }
}
