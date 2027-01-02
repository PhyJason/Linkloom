//! Two-key, one-share audio gate. Receiving control capability is not capture consent.
use crate::{
    audio, audio_queue,
    model::{Model, Shared},
    wire::{Msg, Wire},
};
use anyhow::Result;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

#[derive(Default)]
pub(crate) struct AudioSession {
    input: Option<Capture>,
    playback: Option<audio::Playback>,
    host_active: bool,
    desktop_check: Option<Instant>,
    #[cfg(test)]
    synthetic_capture: bool,
}

struct Capture {
    device: audio::Capture,
    stream: Arc<audio_queue::Stream>,
    announced: bool,
}

impl Drop for Capture {
    fn drop(&mut self) {
        // Invalidate queued packets before asynchronous WASAPI shutdown.
        self.stream.stop();
    }
}

fn scope(m: &Model, id: u32, phase: &str) -> bool {
    !m.stopped
        && !m.mini
        && m.link.phase == "ready"
        && m.link.encrypted
        && m.link.extra.caps.audio
        && !m.link.mobile
        && m.sharing
            .as_ref()
            .is_some_and(|share| share.id == id && share.side == "view" && share.phase == phase)
}

impl AudioSession {
    pub(crate) fn consent(&mut self, app: &Shared, w: &Wire, id: u32, on: bool) -> Result<()> {
        let mut m = app.lock().unwrap();
        if scope(&m, id, "receiving") {
            m.link.extra.view.audio_allowed = on;
            drop(m);
            self.poll_host(app, w, id)?;
        }
        Ok(())
    }

    pub(crate) fn want_playback(
        &mut self,
        app: &Shared,
        w: &Wire,
        id: u32,
        on: bool,
    ) -> Result<()> {
        let mut m = app.lock().unwrap();
        if !scope(&m, id, "sending") || m.link.extra.view.audio_requested == on {
            return Ok(());
        }
        if !on {
            self.host_active = false;
            self.playback = None;
            m.link.extra.view.audio_active = false;
        }
        m.link.extra.view.audio_requested = on;
        w.send(Msg::AudioWant(id, on))
    }

    pub(crate) fn peer_wants(&mut self, app: &Shared, w: &Wire, id: u32, on: bool) -> Result<()> {
        let mut m = app.lock().unwrap();
        if scope(&m, id, "receiving") {
            m.link.extra.view.audio_requested = on;
            drop(m);
            self.poll_host(app, w, id)?;
        }
        Ok(())
    }

    pub(crate) fn peer_status(&mut self, app: &Shared, w: &Wire, id: u32, on: bool) -> Result<()> {
        let m = app.lock().unwrap();
        if scope(&m, id, "sending") && m.link.extra.view.audio_requested {
            drop(m);
            if on {
                self.host_active = true;
                self.poll_viewer(app, w, id)?;
            } else {
                self.want_playback(app, w, id, false)?;
            }
        }
        Ok(())
    }

    pub(crate) fn packet(&self, app: &Shared, id: u32, data: Zeroizing<Vec<u8>>) -> Result<()> {
        if let Some(output) = &self.playback {
            let m = app.lock().unwrap();
            if self.host_active && scope(&m, id, "sending") && m.link.extra.view.audio_requested {
                output.push(data)?;
            }
        }
        Ok(())
    }

    pub(crate) fn poll(&mut self, app: &Shared, w: &Wire, id: u32) -> Result<()> {
        self.poll_host(app, w, id)?;
        self.poll_viewer(app, w, id)
    }

    fn stop_capture(&mut self, app: &Shared, w: &Wire, id: u32) -> Result<()> {
        if let Some(capture) = self.input.take() {
            let announced = capture.announced;
            drop(capture);
            app.lock().unwrap().link.extra.view.audio_active = false;
            if announced {
                w.send(Msg::AudioStatus(id, false))?;
            }
        }
        Ok(())
    }

    fn failed_capture(&mut self, app: &Shared, w: &Wire, id: u32, problem: String) -> Result<()> {
        {
            let mut m = app.lock().unwrap();
            m.link.extra.view.audio_allowed = false;
            m.note(problem);
        }
        let announced = self.input.as_ref().is_some_and(|s| s.announced);
        self.stop_capture(app, w, id)?;
        if !announced {
            w.send(Msg::AudioStatus(id, false))?;
        }
        Ok(())
    }

    fn poll_host(&mut self, app: &Shared, w: &Wire, id: u32) -> Result<()> {
        let should_capture = {
            let mut m = app.lock().unwrap();
            let allowed_scope = scope(&m, id, "receiving");
            if !allowed_scope && self.input.is_some() {
                m.link.extra.view.audio_allowed = false;
                m.link.extra.view.audio_requested = false;
            }
            allowed_scope && m.link.extra.view.audio_allowed && m.link.extra.view.audio_requested
        };
        if !should_capture {
            self.desktop_check = None;
            return self.stop_capture(app, w, id);
        }
        // Audio may continue even while video is deliberately sampled slowly;
        // never depend on the next video frame to discover a secure desktop.
        let now = Instant::now();
        if self
            .desktop_check
            .is_none_or(|t| now.duration_since(t) >= Duration::from_millis(100))
        {
            self.desktop_check = Some(now);
            if !crate::unattended::environment_allowed() {
                return self.failed_capture(app, w, id, "已停止共享声音：本机不在普通桌面".into());
            }
        }
        if let Some(capture) = self.input.as_mut() {
            if let Some(problem) = capture.device.failure() {
                return self.failed_capture(app, w, id, problem);
            }
            if !capture.announced && capture.device.ready() {
                w.send(Msg::AudioStatus(id, true))?;
                capture.announced = true;
                capture.stream.enable();
                app.lock().unwrap().link.extra.view.audio_active = true;
            }
            return Ok(());
        }
        let stream = Arc::<audio_queue::Stream>::default();
        let lane = w.audio.clone();
        let pending = stream.clone();
        let emit = move |packet| {
            lane.offer(&pending, id, packet);
        };
        #[cfg(not(test))]
        let opened = audio::Capture::start(emit);
        #[cfg(test)]
        let opened = if self.synthetic_capture {
            audio::Capture::synthetic(emit)
        } else {
            audio::Capture::start(emit)
        };
        match opened {
            Ok(device) => {
                self.input = Some(Capture {
                    device,
                    stream,
                    announced: false,
                })
            }
            Err(error) => {
                return self.failed_capture(app, w, id, format!("无法启用系统音频共享：{error}"))
            }
        }
        Ok(())
    }

    fn failed_playback(&mut self, app: &Shared, w: &Wire, id: u32, problem: String) -> Result<()> {
        let mut m = app.lock().unwrap();
        self.playback = None;
        self.host_active = false;
        m.link.extra.view.audio_active = false;
        m.link.extra.view.audio_requested = false;
        m.note(problem);
        w.send(Msg::AudioWant(id, false))
    }

    fn poll_viewer(&mut self, app: &Shared, w: &Wire, id: u32) -> Result<()> {
        let (requested, allowed_scope) = {
            let m = app.lock().unwrap();
            (m.link.extra.view.audio_requested, scope(&m, id, "sending"))
        };
        // The host's view also tracks a peer request; never act like its viewer.
        if !allowed_scope {
            if self.playback.take().is_some() || self.host_active {
                self.host_active = false;
                let mut m = app.lock().unwrap();
                m.link.extra.view.audio_active = false;
                m.link.extra.view.audio_requested = false;
                w.send(Msg::AudioWant(id, false))?;
            }
            return Ok(());
        }
        if !requested || !self.host_active {
            if self.playback.take().is_some() {
                app.lock().unwrap().link.extra.view.audio_active = false;
            }
            return Ok(());
        }
        if let Some(output) = &self.playback {
            if let Some(problem) = output.failure() {
                return self.failed_playback(app, w, id, problem);
            }
            if output.ready() {
                app.lock().unwrap().link.extra.view.audio_active = true;
            }
        } else {
            match audio::Playback::start() {
                Ok(output) => self.playback = Some(output),
                Err(error) => {
                    return self.failed_playback(app, w, id, format!("无法播放远程音频：{error}"))
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Config, Sharing};
    #[test]
    fn scope_is_current_encrypted_live_screen_not_edge_or_phone() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let shared = Model::new(Config {
            name: "audio-test".into(),
            dir: temp.path().to_owned(),
            visible: false,
            side: crate::model::default_side(),
            encrypted: true,
            password: String::new(),
        });
        let mut m = shared.lock().unwrap();
        m.sharing = Some(Sharing {
            id: 11,
            side: "view".into(),
            phase: "receiving",
            touch: false,
        });
        m.link.phase = "ready";
        m.link.encrypted = true;
        assert!(!scope(&m, 11, "receiving"));
        m.link.extra.caps.audio = true;
        assert!(scope(&m, 11, "receiving"));
        assert!(!scope(&m, 10, "receiving"));
        assert!(!scope(&m, 11, "sending"));
        m.sharing.as_mut().unwrap().side = "edge-top".into();
        assert!(!scope(&m, 11, "receiving"));
        m.sharing.as_mut().unwrap().side = "view".into();
        m.link.encrypted = false;
        assert!(!scope(&m, 11, "receiving"));
        m.link.encrypted = true;
        m.mini = true;
        assert!(!scope(&m, 11, "receiving"));
        Ok(())
    }
}
