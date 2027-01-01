//! Android control requests and one-time, explicitly approved projection sessions.
use crate::{
    input::InputEvent,
    model::{Shared, Sharing},
    video::{Decoder, FrameRate, Stream},
    wire::{Gesture, Msg, Wire},
};
use anyhow::Result;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

#[derive(Default)]
pub(crate) struct Kvm {
    pub(crate) id: Option<u32>,
    pub(crate) viewing: bool,
    pub(crate) decoder: Decoder,
    deadline: Option<Instant>,
    projection: Option<Arc<Stream>>,
}

impl Drop for Kvm {
    fn drop(&mut self) {
        if let Some(stream) = self.projection.take() {
            stream.stop();
        }
    }
}

impl Kvm {
    pub(crate) fn request(&mut self, app: &Shared, w: &Wire, id: u32, side: String, switch: Option<(u32,u8)>) -> Result<()> {
        let mut m = app.lock().unwrap();
        if (self.id.is_some() && switch.is_none())
            || m.stopped
            || !matches!(side.as_str(), "mobile" | "view")
            || m.link.phase != "ready"
            || m.link.mobile
        {
            return Ok(());
        }
        if let Some((old, slot)) = switch {
            w.send(Msg::SwitchDisplay(id, old, slot))?;
            *self = Self::default();
            m.frame = None;
            #[cfg(target_os = "android")]
            crate::frame_changed();
        } else {
            w.send(Msg::Control(id, side.clone()))?;
        }
        m.link.extra.view = Default::default();
        self.id = Some(id);
        self.deadline = Some(Instant::now() + Duration::from_secs(60));
        m.sharing = Some(Sharing {
            id,
            phase: "asking",
            side,
            touch: false,
        });
        Ok(())
    }
    pub(crate) fn begin(&mut self, app: &Shared, w: &Wire, id: u32) -> Result<()> {
        if self.id != Some(id) || self.deadline.is_none() {
            return Ok(());
        }
        if self.expired() {
            return self.stop(app, w, id, true);
        }
        let mut m = app.lock().unwrap();
        if let Some(s) = m.sharing.as_mut().filter(|s| {
            s.id == id && s.phase == "asking" && matches!(s.side.as_str(), "mobile" | "view")
        }) {
            w.send(Msg::Event(id, InputEvent::Begin))?;
            self.deadline = None;
            self.viewing = s.side == "view";
            s.phase = "sending";
        }
        Ok(())
    }
    pub(crate) fn incoming(&mut self, app: &Shared, w: &Wire, id: u32, side: String) -> Result<()> {
        let mut m = app.lock().unwrap();
        if self.id.is_some()
            || m.link.mobile
            || side != "phone"
            || m.stopped
            || m.link.phase != "ready"
        {
            return w.send(Msg::Stop(id));
        }
        self.id = Some(id);
        self.deadline = Some(Instant::now() + Duration::from_secs(120));
        m.link.extra.view = Default::default();
        m.sharing = Some(Sharing {
            id,
            phase: "offer",
            side,
            touch: false,
        });
        Ok(())
    }
    pub(crate) fn permit(
        &mut self,
        app: &Shared,
        w: &Wire,
        id: u32,
        ok: bool,
        touch: bool,
    ) -> Result<()> {
        if self.id != Some(id) {
            return Ok(());
        }
        if !ok || self.expired() {
            return self.stop(app, w, id, true);
        }
        let mut m = app.lock().unwrap();
        if let Some(s) = m
            .sharing
            .as_mut()
            .filter(|s| s.side == "phone" && s.phase == "offer" && s.id == id)
        {
            w.send(Msg::PhoneAllow(id, touch))?;
            self.projection = Some(Arc::default());
            self.deadline = Some(Instant::now() + Duration::from_secs(12));
            s.phase = "receiving";
            s.touch = touch;
        }
        Ok(())
    }
    pub(crate) fn touch(&self, app: &Shared, id: u32, g: Gesture) {
        if (32..=1500).contains(&g.ms) {
            self.input(app, id, crate::wire::PhoneInput::Gesture(g));
        }
    }
    pub(crate) fn navigate(&self, app: &Shared, id: u32, nav: crate::wire::Navigation) {
        self.input(app, id, crate::wire::PhoneInput::Navigate { nav });
    }
    pub(crate) fn set_frame_rate(&self, app: &Shared, id: u32, rate: FrameRate) {
        if self.id != Some(id) || self.projection.is_none() {
            return;
        }
        let mut m = app.lock().unwrap();
        if crate::features::frame_rate_host(&m, id, "phone", rate) {
            m.link.extra.view.frame_rate = rate;
        }
    }
    fn input(&self, app: &Shared, id: u32, g: crate::wire::PhoneInput) {
        if self.id != Some(id)
            || !self
                .projection
                .as_ref()
                .and_then(|stream| stream.last_written())
                .is_some_and(|t| t.elapsed() < Duration::from_secs(3))
        {
            return;
        }
        let mut m = app.lock().unwrap();
        if m.sharing
            .as_ref()
            .is_some_and(|s| s.id == id && s.side == "phone" && s.phase == "receiving" && s.touch)
        {
            // Do not build up a backlog of gestures against a changing screen.
            m.gesture = Some((Instant::now(), g));
        }
    }
    fn expired(&self) -> bool {
        self.deadline.is_some_and(|t| Instant::now() >= t)
    }
    pub(crate) fn poll(&mut self, app: &Shared, w: &Wire) -> Result<()> {
        let Some(id) = self.id else { return Ok(()) };
        if let Some(written) = self.projection.as_ref().and_then(|s| s.last_written()) {
            self.deadline = Some(written + Duration::from_secs(12));
        }
        if self.expired() {
            self.stop(app, w, id, true)?;
            app.lock().unwrap().note("遥控请求超时或投屏已中断");
        } else if let Some(stream) = &self.projection {
            let frame = app.lock().unwrap().frame.take();
            if let Some(f) = frame {
                // Only hand ownership to the writer. A congested upload can
                // never block polling, receiving Stop, or expiring a gesture.
                w.video.frame(stream, id, f)?;
            }
        }
        Ok(())
    }
    pub(crate) fn stop(&mut self, app: &Shared, w: &Wire, id: u32, notify: bool) -> Result<()> {
        if self.id != Some(id) {
            return Ok(());
        }
        *self = Self::default();
        let mut m = app.lock().unwrap();
        m.sharing = None;
        m.link.extra.view = Default::default();
        m.frame = None;
        #[cfg(target_os = "android")]
        crate::frame_changed();
        m.gesture = None;
        if notify {
            w.send(Msg::Stop(id))?
        } else {
            m.note("电脑拒绝或结束了本次遥控")
        }
        Ok(())
    }
    pub(crate) fn event(&mut self, _: &Shared, _: &Wire, _: u32, _: InputEvent) -> Result<()> {
        // Windows keyboard/mouse events never control an Android device.
        Ok(())
    }
    pub(crate) fn rearm(&mut self, app: &Shared, w: &Wire, id: u32) -> Result<()> {
        self.stop(app, w, id, true)
    }
}
