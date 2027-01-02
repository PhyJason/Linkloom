//! Pairing-bound Windows H.264 WebRTC video track session controller.
//! Only activates on an already authorized "view" share over a verified
//! "WebRTC 直连" pairing where both peers negotiated `caps.h264_video`.
use crate::{
    model::{Model, Shared},
    screen,
    video::{self, Bitrate, FrameRate, Quality, Resolution},
    windows_h264::{self, Backend, Config, Decoder, Encoder, Pixels, Plane, Submitted},
    wire::{Msg, Wire},
};
use anyhow::{bail, ensure, Result};
use crossbeam_channel::{bounded, Receiver, RecvTimeoutError, Sender, TryRecvError};
use linkloom_rtc::media_track::{EncodedVideo, VideoAnswer, VideoOffer, VideoSendTrack, MAX_VIDEO_SDP_BYTES};
use std::{
    collections::VecDeque,
    net::Ipv4Addr,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};

const PROFILE_LEVEL_ID: &str = "42e01f";
const SIGNAL_GATHER: Duration = Duration::from_secs(5);
const ANSWER_WAIT: Duration = Duration::from_secs(8);
const CONNECT_WAIT: Duration = Duration::from_secs(7);
const CURSOR_REFRESH: Duration = Duration::from_millis(250);
const DEFAULT_FPS: u32 = 30;
const DEFAULT_BPS: u32 = 8_000_000;

enum HostOut {
    Offer {
        gen: u32,
        profile: String,
        width: u16,
        height: u16,
        fps: u8,
        sdp: String,
    },
    Active {
        gen: u32,
    },
    Fallback {
        gen: u32,
    },
}

enum ViewerOut {
    Answer { gen: u32, sdp: Option<String> },
    Fallback { gen: u32 },
}

struct HostWorker {
    gen: u32,
    stop: Arc<AtomicBool>,
    answer_tx: Option<Sender<Option<String>>>,
    out_rx: Receiver<HostOut>,
}

impl Drop for HostWorker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(tx) = self.answer_tx.take() {
            let _ = tx.try_send(None);
        }
    }
}

struct ViewerWorker {
    gen: u32,
    stop: Arc<AtomicBool>,
    out_rx: Receiver<ViewerOut>,
}

impl Drop for ViewerWorker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

struct PulseGuard(Arc<video::Stream>);

impl Drop for PulseGuard {
    fn drop(&mut self) {
        self.0.stop();
    }
}

#[derive(Default)]
pub(crate) struct H264Session {
    endpoints: Option<(Ipv4Addr, Ipv4Addr)>,
    target: Option<screen::Target>,
    active_id: Option<u32>,
    host_gen: u32,
    viewer_gen: u32,
    host: Option<HostWorker>,
    viewer: Option<ViewerWorker>,
}

impl Drop for H264Session {
    fn drop(&mut self) {
        self.reset_share();
    }
}

fn host_eligible(m: &Model, id: u32, endpoints: Option<(Ipv4Addr, Ipv4Addr)>) -> bool {
    endpoints.is_some()
        && !m.stopped
        && m.link.phase == "ready"
        && m.link.route == "WebRTC 直连"
        && m.link.encrypted
        && m.link.extra.caps.h264_video
        && m.sharing
            .as_ref()
            .is_some_and(|s| s.id == id && s.side == "view" && s.phase == "receiving")
}

fn viewer_eligible(m: &Model, id: u32, endpoints: Option<(Ipv4Addr, Ipv4Addr)>) -> bool {
    endpoints.is_some()
        && !m.stopped
        && m.link.phase == "ready"
        && m.link.route == "WebRTC 直连"
        && m.link.encrypted
        && m.link.extra.caps.h264_video
        && m.sharing
            .as_ref()
            .is_some_and(|s| s.id == id && s.side == "view" && s.phase == "sending")
}

fn valid_offer_params(profile: &str, width: u16, height: u16, fps: u8, sdp: &str) -> bool {
    (128..=1920).contains(&width)
        && width % 2 == 0
        && (128..=1080).contains(&height)
        && height % 2 == 0
        && (1..=120).contains(&fps)
        && profile.len() == 6
        && profile.bytes().all(|c| c.is_ascii_hexdigit())
        && !sdp.is_empty()
        && sdp.len() <= MAX_VIDEO_SDP_BYTES
}

fn sleep_checking(stop: &AtomicBool, total: Duration) {
    let deadline = Instant::now() + total;
    while !stop.load(Ordering::Acquire) {
        let Some(left) = deadline.checked_duration_since(Instant::now()) else {
            break;
        };
        if left.is_zero() {
            break;
        }
        thread::sleep(left.min(Duration::from_millis(10)));
    }
}

fn wait_answer(rx: &Receiver<Option<String>>, stop: &AtomicBool, wait: Duration) -> Option<String> {
    let deadline = Instant::now() + wait;
    while !stop.load(Ordering::Acquire) {
        let Some(left) = deadline.checked_duration_since(Instant::now()) else {
            return None;
        };
        match rx.recv_timeout(left.min(Duration::from_millis(50))) {
            Ok(sdp) => return sdp,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => return None,
        }
    }
    None
}

fn open_encoder(width: u32, height: u32, fps: u32, bitrate: u32) -> Result<Encoder, windows_h264::Error> {
    #[cfg(test)]
    {
        Encoder::open(Config {
            width,
            height,
            fps,
            bitrate,
            backend: Backend::Software,
        })
    }
    #[cfg(not(test))]
    {
        Encoder::open(Config {
            width,
            height,
            fps,
            bitrate,
            backend: Backend::Hardware,
        })
        .or_else(|_| {
            // Explicit fallback to built-in software H.264 MFT when no hardware encoder is usable.
            Encoder::open(Config {
                width,
                height,
                fps,
                bitrate,
                backend: Backend::Software,
            })
        })
    }
}

fn drain_encoder(encoder: &mut Encoder, track: &mut VideoSendTrack) -> Result<()> {
    while let Some(unit) = encoder.receive()? {
        let duration = Duration::from_nanos((unit.duration_100ns.max(1) as u64) * 100)
            .clamp(Duration::from_millis(1), Duration::from_secs(1));
        let sent = track.try_send(EncodedVideo {
            annex_b: unit.annex_b.into(),
            duration,
        })?;
        if !sent && track.take_keyframe_request() {
            encoder.request_keyframe()?;
        }
    }
    Ok(())
}

struct HostParams {
    app: Shared,
    video_tx: video::MediaTx,
    id: u32,
    gen: u32,
    endpoints: (Ipv4Addr, Ipv4Addr),
    target: screen::Target,
    quality: Quality,
    resolution: Resolution,
    width: u32,
    height: u32,
    fps: u32,
    bitrate: u32,
    stop: Arc<AtomicBool>,
    answer_rx: Receiver<Option<String>>,
    out_tx: Sender<HostOut>,
}

fn run_host(p: HostParams) -> Result<()> {
    let (local, remote) = p.endpoints;
    let mut encoder = open_encoder(p.width, p.height, p.fps, p.bitrate)?;
    let offer = VideoOffer::new(local, remote, PROFILE_LEVEL_ID, Instant::now() + SIGNAL_GATHER)?;
    if p.stop.load(Ordering::Acquire) {
        return Ok(());
    }
    let _ = p.out_tx.send(HostOut::Offer {
        gen: p.gen,
        profile: PROFILE_LEVEL_ID.to_owned(),
        width: p.width as u16,
        height: p.height as u16,
        fps: p.fps as u8,
        sdp: offer.sdp().to_owned(),
    });
    let Some(answer_sdp) = wait_answer(&p.answer_rx, &p.stop, ANSWER_WAIT) else {
        if !p.stop.load(Ordering::Acquire) {
            bail!("H.264 answer timed out or rejected");
        }
        return Ok(());
    };
    if p.stop.load(Ordering::Acquire) {
        return Ok(());
    }
    let mut track = offer.connect(&answer_sdp, Instant::now() + CONNECT_WAIT)?;
    if p.stop.load(Ordering::Acquire) {
        track.close();
        return Ok(());
    }
    let _ = p.out_tx.send(HostOut::Active { gen: p.gen });

    let frame_period = Duration::from_nanos(1_000_000_000 / u64::from(p.fps));
    let pulse_stream = PulseGuard(Arc::new(video::Stream::default()));
    let mut last_pulse: Option<((u16, u16), Instant)> = None;
    let mut frame_index = 0u32;
    let mut initial_idr = true;

    let loop_result = (|| -> Result<()> {
        while !p.stop.load(Ordering::Acquire) {
            let tick = Instant::now();
            if track.take_keyframe_request() {
                encoder.request_keyframe()?;
                if initial_idr {
                    initial_idr = false;
                } else {
                    #[cfg(test)]
                    p.app
                        .lock()
                        .unwrap()
                        .h264_test_hooks
                        .pli_received
                        .fetch_add(1, Ordering::AcqRel);
                }
            }
            drain_encoder(&mut encoder, &mut track)?;
            let raw = screen::capture_bgra(&p.target, p.quality, p.resolution, frame_index)?;
            frame_index = frame_index.wrapping_add(1);
            ensure!(
                (raw.width, raw.height) == (p.width, p.height),
                "display dimensions changed"
            );
            match encoder.submit(Pixels::Bgra(Plane {
                data: &raw.bgra,
                pitch: (p.width * 4) as usize,
            }))? {
                Submitted::Accepted => {}
                Submitted::Pending => {
                    drain_encoder(&mut encoder, &mut track)?;
                    sleep_checking(&p.stop, Duration::from_millis(2));
                    continue;
                }
            }
            let cursor = (raw.x, raw.y);
            if last_pulse.is_none_or(|(prev, at)| prev != cursor || at.elapsed() >= CURSOR_REFRESH)
            {
                let _ = p.video_tx.pulse(&pulse_stream.0, p.id, raw.x, raw.y);
                last_pulse = Some((cursor, Instant::now()));
            }
            drain_encoder(&mut encoder, &mut track)?;
            sleep_checking(&p.stop, frame_period.saturating_sub(tick.elapsed()));
        }
        Ok(())
    })();

    track.close();
    loop_result
}

struct ViewerParams {
    app: Shared,
    id: u32,
    gen: u32,
    endpoints: (Ipv4Addr, Ipv4Addr),
    profile: String,
    width: u16,
    height: u16,
    fps: u8,
    sdp: String,
    stop: Arc<AtomicBool>,
    out_tx: Sender<ViewerOut>,
}

fn lookup_unit_size(sizes: &mut VecDeque<(i64, usize)>, pts: i64, fallback: usize) -> usize {
    if let Some(pos) = sizes.iter().position(|(p, _)| *p == pts) {
        let (_, len) = sizes.remove(pos).unwrap();
        len
    } else {
        fallback
    }
}

fn drain_decoder(
    decoder: &mut Decoder,
    app: &Shared,
    id: u32,
    stop: &AtomicBool,
    unit_sizes: &mut VecDeque<(i64, usize)>,
    last_unit_len: usize,
    consecutive_errors: &mut u8,
) -> Result<bool> {
    while let Some(decoded) = decoder.receive()? {
        *consecutive_errors = 0;
        let encoded_bytes = lookup_unit_size(unit_sizes, decoded.pts_100ns, last_unit_len);
        let wake = {
            let mut m = app.lock().unwrap();
            if stop.load(Ordering::Acquire)
                || !m
                    .sharing
                    .as_ref()
                    .is_some_and(|s| s.id == id && s.side == "view" && s.phase == "sending")
            {
                return Ok(false);
            }
            let (x, y) = m.last_cursor;
            m.frame = Some(video::Frame::h264_bmp(decoded.bmp, encoded_bytes, x, y));
            m.frame_cursor = None;
            #[cfg(test)]
            m.h264_test_hooks
                .frames_decoded
                .fetch_add(1, Ordering::AcqRel);
            m.frame_wake.clone()
        };
        if let Some(wake) = wake {
            wake.post();
        }
    }
    Ok(true)
}

fn run_viewer(p: ViewerParams) -> Result<()> {
    let (local, remote) = p.endpoints;
    let answer = VideoAnswer::new(
        local,
        remote,
        &p.profile,
        &p.sdp,
        Instant::now() + SIGNAL_GATHER,
    )?;
    if p.stop.load(Ordering::Acquire) {
        return Ok(());
    }
    let _ = p.out_tx.send(ViewerOut::Answer {
        gen: p.gen,
        sdp: Some(answer.sdp().to_owned()),
    });
    let mut track = answer.connect(Instant::now() + CONNECT_WAIT)?;
    if p.stop.load(Ordering::Acquire) {
        track.close();
        return Ok(());
    }
    let mut decoder = Decoder::open(u32::from(p.width), u32::from(p.height), u32::from(p.fps))?;
    let pts_step = (10_000_000 / i64::from(p.fps)).max(1);
    let mut next_pts = 0i64;
    let mut consecutive_errors = 0u8;
    let mut unit_sizes: VecDeque<(i64, usize)> = VecDeque::with_capacity(8);
    let mut last_unit_len = 0usize;

    let loop_result = (|| -> Result<()> {
        while !p.stop.load(Ordering::Acquire) {
            #[cfg(test)]
            if p.app
                .lock()
                .unwrap()
                .h264_test_hooks
                .request_keyframe
                .swap(false, Ordering::AcqRel)
            {
                track.request_keyframe();
            }
            let unit = match track.recv_timeout(Duration::from_millis(40)) {
                Ok(Some(unit)) => unit,
                Ok(None) => continue,
                Err(e) => {
                    if p.stop.load(Ordering::Acquire) {
                        return Ok(());
                    }
                    return Err(e);
                }
            };
            let unit_len = unit.annex_b.len();
            last_unit_len = unit_len;
            let step = (|| -> Result<bool> {
                let accepted = match decoder.submit(&unit.annex_b, next_pts)? {
                    Submitted::Accepted => true,
                    Submitted::Pending => {
                        if !drain_decoder(
                            &mut decoder,
                            &p.app,
                            p.id,
                            &p.stop,
                            &mut unit_sizes,
                            last_unit_len,
                            &mut consecutive_errors,
                        )? {
                            return Ok(false);
                        }
                        decoder.submit(&unit.annex_b, next_pts)? == Submitted::Accepted
                    }
                };
                if accepted {
                    if unit_sizes.len() == 8 {
                        unit_sizes.pop_front();
                    }
                    unit_sizes.push_back((next_pts, unit_len));
                    next_pts += pts_step;
                } else {
                    track.request_keyframe();
                }
                drain_decoder(
                    &mut decoder,
                    &p.app,
                    p.id,
                    &p.stop,
                    &mut unit_sizes,
                    last_unit_len,
                    &mut consecutive_errors,
                )
            })();
            match step {
                Ok(true) => {}
                Ok(false) => break,
                Err(e) => {
                    consecutive_errors = consecutive_errors.saturating_add(1);
                    if consecutive_errors <= 3 {
                        track.request_keyframe();
                        decoder = Decoder::open(
                            u32::from(p.width),
                            u32::from(p.height),
                            u32::from(p.fps),
                        )?;
                        unit_sizes.clear();
                    } else {
                        return Err(e);
                    }
                }
            }
        }
        Ok(())
    })();

    track.close();
    loop_result
}

impl H264Session {
    pub(crate) fn endpoints(&self) -> Option<(Ipv4Addr, Ipv4Addr)> {
        self.endpoints
    }

    pub(crate) fn set_endpoints(&mut self, endpoints: Option<(Ipv4Addr, Ipv4Addr)>) {
        self.endpoints = endpoints;
    }

    pub(crate) fn reset_share(&mut self) {
        self.host = None;
        self.viewer = None;
        self.target = None;
        self.active_id = None;
        self.viewer_gen = 0;
    }

    fn next_gen(&mut self) -> u32 {
        self.host_gen = self.host_gen.wrapping_add(1).max(1);
        self.host_gen
    }

    pub(crate) fn start_host(
        &mut self,
        app: &Shared,
        w: &Wire,
        id: u32,
        target: screen::Target,
        jpeg_sender: Option<&video::Sender>,
    ) {
        let Some(endpoints) = self.endpoints else {
            return;
        };
        let Some(sender) = jpeg_sender else {
            return;
        };
        if !host_eligible(&app.lock().unwrap(), id, self.endpoints) {
            return;
        }
        self.target = Some(target.clone());
        self.active_id = Some(id);
        let (quality, frame_rate, bitrate, resolution) = sender.snapshot();
        self.spawn_host(app, w, id, endpoints, target, quality, frame_rate, bitrate, resolution);
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn_host(
        &mut self,
        app: &Shared,
        w: &Wire,
        id: u32,
        endpoints: (Ipv4Addr, Ipv4Addr),
        target: screen::Target,
        quality: Quality,
        frame_rate: FrameRate,
        bitrate: Bitrate,
        resolution: Resolution,
    ) {
        let Ok((width, height)) = screen::h264_dimensions(&target, quality, resolution) else {
            return;
        };
        let fps = frame_rate.as_fps().unwrap_or(DEFAULT_FPS).clamp(1, 120);
        let bps = bitrate.as_bps().unwrap_or(DEFAULT_BPS).clamp(128_000, 60_000_000);
        self.host = None;
        let gen = self.next_gen();
        let stop = Arc::new(AtomicBool::new(false));
        let (answer_tx, answer_rx) = bounded(1);
        let (out_tx, out_rx) = bounded(8);
        let params = HostParams {
            app: app.clone(),
            video_tx: w.video.clone(),
            id,
            gen,
            endpoints,
            target,
            quality,
            resolution,
            width,
            height,
            fps,
            bitrate: bps,
            stop: stop.clone(),
            answer_rx,
            out_tx: out_tx.clone(),
        };
        let worker_stop = stop.clone();
        let spawned = thread::Builder::new()
            .name("linkloom-h264-host".into())
            .spawn(move || {
                if let Err(_err) = run_host(params) {
                    if !worker_stop.load(Ordering::Acquire) {
                        let _ = out_tx.send(HostOut::Fallback { gen });
                    }
                }
            });
        if spawned.is_ok() {
            self.host = Some(HostWorker {
                gen,
                stop,
                answer_tx: Some(answer_tx),
                out_rx,
            });
        }
    }

    pub(crate) fn reconfigure(
        &mut self,
        app: &Shared,
        w: &Wire,
        id: u32,
        jpeg_sender: Option<&video::Sender>,
    ) {
        let Some(sender) = jpeg_sender else {
            return;
        };
        let Some(target) = self.target.clone() else {
            return;
        };
        if self.active_id != Some(id) {
            return;
        }
        sender.set_paused(false);
        self.host = None;
        self.start_host(app, w, id, target, Some(sender));
    }

    pub(crate) fn on_answer(
        &mut self,
        app: &Shared,
        id: u32,
        gen: u32,
        sdp: Option<String>,
        jpeg_sender: Option<&video::Sender>,
    ) {
        if self.active_id != Some(id) {
            return;
        }
        let Some(host) = self.host.as_mut().filter(|h| h.gen == gen) else {
            return;
        };
        match sdp {
            Some(answer) if !answer.is_empty() && answer.len() <= MAX_VIDEO_SDP_BYTES => {
                if let Some(tx) = host.answer_tx.take() {
                    if tx.try_send(Some(answer)).is_err() {
                        self.host = None;
                        if let Some(sender) = jpeg_sender {
                            sender.set_paused(false);
                        }
                    }
                }
            }
            _ => {
                self.host = None;
                if let Some(sender) = jpeg_sender {
                    sender.set_paused(false);
                }
                #[cfg(test)]
                app.lock()
                    .unwrap()
                    .h264_test_hooks
                    .fallback_count
                    .fetch_add(1, Ordering::AcqRel);
                let _ = app;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn on_offer(
        &mut self,
        app: &Shared,
        w: &Wire,
        id: u32,
        gen: u32,
        profile: String,
        width: u16,
        height: u16,
        fps: u8,
        sdp: String,
    ) -> Result<()> {
        let rejected = {
            let m = app.lock().unwrap();
            #[cfg(test)]
            let test_reject = m.h264_test_hooks.reject_offer.load(Ordering::Acquire);
            #[cfg(not(test))]
            let test_reject = false;
            test_reject
                || !viewer_eligible(&m, id, self.endpoints)
                || gen == 0
                || gen <= self.viewer_gen
                || !valid_offer_params(&profile, width, height, fps, &sdp)
        };
        if rejected {
            #[cfg(test)]
            app.lock()
                .unwrap()
                .h264_test_hooks
                .fallback_count
                .fetch_add(1, Ordering::AcqRel);
            return w.send(Msg::VideoRtcAnswer { id, gen, sdp: None });
        }
        let endpoints = self.endpoints.unwrap();
        self.active_id = Some(id);
        self.viewer_gen = gen;
        self.viewer = None;
        let stop = Arc::new(AtomicBool::new(false));
        let (out_tx, out_rx) = bounded(8);
        let params = ViewerParams {
            app: app.clone(),
            id,
            gen,
            endpoints,
            profile,
            width,
            height,
            fps,
            sdp,
            stop: stop.clone(),
            out_tx: out_tx.clone(),
        };
        let worker_stop = stop.clone();
        let spawned = thread::Builder::new()
            .name("linkloom-h264-viewer".into())
            .spawn(move || {
                if let Err(_err) = run_viewer(params) {
                    if !worker_stop.load(Ordering::Acquire) {
                        let _ = out_tx.send(ViewerOut::Fallback { gen });
                    }
                }
            });
        if spawned.is_ok() {
            self.viewer = Some(ViewerWorker { gen, stop, out_rx });
            Ok(())
        } else {
            #[cfg(test)]
            app.lock()
                .unwrap()
                .h264_test_hooks
                .fallback_count
                .fetch_add(1, Ordering::AcqRel);
            w.send(Msg::VideoRtcAnswer { id, gen, sdp: None })
        }
    }

    pub(crate) fn on_fallback(
        &mut self,
        app: &Shared,
        id: u32,
        gen: u32,
        jpeg_sender: Option<&video::Sender>,
    ) {
        if self.active_id != Some(id) {
            return;
        }
        let mut matched = false;
        if self.host.as_ref().is_some_and(|h| h.gen == gen) {
            self.host = None;
            if let Some(sender) = jpeg_sender {
                sender.set_paused(false);
            }
            matched = true;
        }
        if self.viewer.as_ref().is_some_and(|v| v.gen == gen) {
            self.viewer = None;
            matched = true;
        }
        if matched {
            #[cfg(test)]
            app.lock()
                .unwrap()
                .h264_test_hooks
                .fallback_count
                .fetch_add(1, Ordering::AcqRel);
            let _ = app;
        }
    }

    pub(crate) fn poll(
        &mut self,
        app: &Shared,
        w: &Wire,
        id: u32,
        jpeg_sender: Option<&video::Sender>,
    ) -> Result<()> {
        if self.active_id != Some(id) {
            return Ok(());
        }
        let mut host_fallback = None;
        if let Some(host) = &self.host {
            let gen = host.gen;
            loop {
                match host.out_rx.try_recv() {
                    Ok(HostOut::Offer {
                        gen,
                        profile,
                        width,
                        height,
                        fps,
                        sdp,
                    }) => {
                        w.send(Msg::VideoRtcOffer {
                            id,
                            gen,
                            profile,
                            width,
                            height,
                            fps,
                            sdp,
                        })?;
                    }
                    Ok(HostOut::Active { gen: active_gen }) => {
                        if active_gen == gen && !host.stop.load(Ordering::Acquire) {
                            if let Some(sender) = jpeg_sender {
                                sender.set_paused(true);
                            }
                        }
                    }
                    Ok(HostOut::Fallback { gen: fb_gen }) => {
                        host_fallback = Some(fb_gen);
                        break;
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        host_fallback = Some(gen);
                        break;
                    }
                }
            }
        }
        if let Some(fb_gen) = host_fallback {
            self.host = None;
            if let Some(sender) = jpeg_sender {
                sender.set_paused(false);
            }
            #[cfg(test)]
            app.lock()
                .unwrap()
                .h264_test_hooks
                .fallback_count
                .fetch_add(1, Ordering::AcqRel);
            let _ = app;
            w.send(Msg::VideoRtcFallback { id, gen: fb_gen })?;
        }

        let mut viewer_fallback = None;
        if let Some(viewer) = &self.viewer {
            let gen = viewer.gen;
            loop {
                match viewer.out_rx.try_recv() {
                    Ok(ViewerOut::Answer { gen, sdp }) => {
                        w.send(Msg::VideoRtcAnswer { id, gen, sdp })?;
                    }
                    Ok(ViewerOut::Fallback { gen: fb_gen }) => {
                        viewer_fallback = Some(fb_gen);
                        break;
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        viewer_fallback = Some(gen);
                        break;
                    }
                }
            }
        }
        if let Some(fb_gen) = viewer_fallback {
            self.viewer = None;
            #[cfg(test)]
            app.lock()
                .unwrap()
                .h264_test_hooks
                .fallback_count
                .fetch_add(1, Ordering::AcqRel);
            let _ = app;
            w.send(Msg::VideoRtcFallback { id, gen: fb_gen })?;
        }
        Ok(())
    }
}
