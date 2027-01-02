//! Bounded H.264 WebRTC track bridge for callers that already own signaling,
//! authorization, capture and decode lifecycles. Not used by the data-only session.
use anyhow::{bail, ensure, Context, Result};
use bytes::{Bytes, BytesMut};
use std::{
    net::{IpAddr, Ipv4Addr},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
use tokio::{runtime::Builder, sync::mpsc, task::JoinHandle, time::timeout};
use webrtc::{
    api::{
        interceptor_registry::register_default_interceptors,
        media_engine::{MediaEngine, MIME_TYPE_H264},
        setting_engine::SettingEngine,
        APIBuilder,
    },
    ice::{mdns::MulticastDnsMode, network_type::NetworkType},
    interceptor::registry::Registry,
    media::Sample,
    peer_connection::{configuration::RTCConfiguration, RTCPeerConnection},
    rtcp::payload_feedbacks::picture_loss_indication::PictureLossIndication,
    rtp::{codecs::h264::H264Packet, packet::Packet, packetizer::Depacketizer},
    rtp_transceiver::{
        rtp_codec::{RTCRtpCodecCapability, RTCRtpCodecParameters, RTPCodecType},
        RTCPFeedback,
    },
    track::{
        track_local::track_local_static_sample::TrackLocalStaticSample, track_remote::TrackRemote,
    },
};

pub const MAX_ACCESS_UNIT: usize = 2 * 1024 * 1024;
const QUEUE: usize = 2;
const CLOCK: u32 = 90_000;
const START: &[u8] = &[0, 0, 0, 1];
const PLI_INTERVAL: Duration = Duration::from_millis(250);

fn capability(profile_level_id: &str) -> Result<RTCRtpCodecCapability> {
    ensure!(
        profile_level_id.len() == 6 && profile_level_id.bytes().all(|c| c.is_ascii_hexdigit()),
        "invalid H.264 profile-level-id"
    );
    Ok(RTCRtpCodecCapability {
        mime_type: MIME_TYPE_H264.into(),
        clock_rate: CLOCK,
        sdp_fmtp_line: format!(
            "level-asymmetry-allowed=1;packetization-mode=1;profile-level-id={}",
            profile_level_id.to_ascii_lowercase(),
        ),
        rtcp_feedback: vec![RTCPFeedback {
            typ: "nack".into(),
            parameter: "pli".into(),
        }],
        ..Default::default()
    })
}

/// Register H.264 on the caller's media engine before creating peers.
/// A separate negotiated profile and verified peer/consent remain the caller's responsibility.
pub fn register_h264(media: &mut MediaEngine, profile_level_id: &str, payload: u8) -> Result<()> {
    ensure!(
        (96..=127).contains(&payload),
        "expected dynamic RTP payload type"
    );
    media.register_codec(
        RTCRtpCodecParameters {
            capability: capability(profile_level_id)?,
            payload_type: payload,
            ..Default::default()
        },
        RTPCodecType::Video,
    )?;
    Ok(())
}

pub struct EncodedVideo {
    /// Exactly one Annex B access unit. Each IDR must include SPS and PPS.
    pub annex_b: Bytes,
    pub duration: Duration,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ReceivedVideo {
    /// One reassembled Annex B access unit, with four-byte start codes.
    pub annex_b: Bytes,
    pub rtp_timestamp: u32,
    pub keyframe: bool,
}

pub struct H264Sender {
    tx: mpsc::Sender<EncodedVideo>,
    writer: JoinHandle<()>,
    feedback: JoinHandle<()>,
    requested: Arc<AtomicBool>,
    needs_keyframe: bool,
}

impl H264Sender {
    /// Create before SDP negotiation; begin queueing only once connected.
    pub async fn attach(pc: &RTCPeerConnection, profile_level_id: &str) -> Result<Self> {
        let track = Arc::new(TrackLocalStaticSample::new(
            capability(profile_level_id)?,
            "h264".into(),
            "linkloom-video".into(),
        ));
        let rtp = pc.add_track(track.clone()).await?;
        let (tx, mut rx) = mpsc::channel::<EncodedVideo>(QUEUE);
        let writer = tokio::spawn(async move {
            while let Some(unit) = rx.recv().await {
                if track
                    .write_sample(&Sample {
                        data: unit.annex_b,
                        duration: unit.duration,
                        ..Default::default()
                    })
                    .await
                    .is_err()
                {
                    break;
                }
            }
        });
        let requested = Arc::new(AtomicBool::new(true));
        let event = requested.clone();
        let feedback = tokio::spawn(async move {
            let Some(ssrc) = rtp.get_parameters().await.encodings.first().map(|e| e.ssrc) else {
                return;
            };
            while let Ok((packets, _)) = rtp.read_rtcp().await {
                if packets.iter().any(|pkt| {
                    pkt.as_any()
                        .downcast_ref::<PictureLossIndication>()
                        .is_some_and(|pli| pli.media_ssrc == ssrc)
                }) {
                    event.store(true, Ordering::Release);
                }
            }
        });
        Ok(Self {
            tx,
            writer,
            feedback,
            requested,
            needs_keyframe: true,
        })
    }

    /// A coalesced request: initial IDR, remote PLI, or a locally dropped frame.
    pub fn take_keyframe_request(&self) -> bool {
        self.requested.swap(false, Ordering::AcqRel)
    }

    /// Returns false on backlog or while waiting for an IDR after a dropped
    /// frame. Does not block the capture thread or feed broken prediction chains.
    pub fn try_send(&mut self, unit: EncodedVideo) -> Result<bool> {
        ensure!(
            (Duration::from_millis(1)..=Duration::from_secs(1)).contains(&unit.duration),
            "invalid access unit duration"
        );
        let keyframe = is_keyframe(&unit.annex_b)?;
        if self.needs_keyframe && !keyframe {
            return Ok(false);
        }
        match self.tx.try_send(unit) {
            Ok(()) => {
                self.needs_keyframe = false;
                Ok(true)
            }
            Err(mpsc::error::TrySendError::Full(_)) => {
                self.needs_keyframe = true;
                self.requested.store(true, Ordering::Release);
                Ok(false)
            }
            Err(mpsc::error::TrySendError::Closed(_)) => bail!("H.264 track closed"),
        }
    }
}

impl Drop for H264Sender {
    fn drop(&mut self) {
        self.writer.abort();
        self.feedback.abort();
    }
}

/// Iterate NALs without allocating a descriptor for every untrusted NAL.
fn is_keyframe(bytes: &[u8]) -> Result<bool> {
    ensure!(
        (4..=MAX_ACCESS_UNIT).contains(&bytes.len()),
        "invalid access unit size"
    );
    let mut data = bytes;
    let (mut sps, mut pps, mut idr, mut delta) = (false, false, false, false);
    while !data.is_empty() {
        let prefix = if data.starts_with(START) {
            4
        } else if data.starts_with(&[0, 0, 1]) {
            3
        } else {
            bail!("expected Annex B start code");
        };
        let tail = &data[prefix..];
        let len = tail
            .windows(3)
            .position(|w| w == [0, 0, 1])
            .map_or(tail.len(), |at| {
                at - usize::from(at > 0 && tail[at - 1] == 0)
            });
        ensure!(len >= 2 && tail[0] & 0x80 == 0, "invalid Annex B NAL");
        match tail[0] & 31 {
            1..=4 => delta = true,
            5 => {
                ensure!(sps && pps, "IDR needs preceding SPS/PPS");
                idr = true;
            }
            7 => sps = true,
            8 => pps = true,
            6 | 9 | 12 => {}
            _ => bail!("unsupported H.264 NAL"),
        }
        data = &tail[len..];
    }
    ensure!(idr ^ delta, "expected one IDR or inter access unit");
    Ok(idr)
}

/// Validate aggregation/fragments before handing them to the depacketizer.
/// In particular, a STAP-A tail shorter than a full length field is invalid.
fn checked_rtp(payload: &[u8], fu_type: &mut Option<u8>) -> Result<()> {
    ensure!(
        payload.len() >= 2 && payload[0] & 0x80 == 0,
        "invalid H.264 RTP payload"
    );
    let kind = payload[0] & 31;
    if kind != 28 {
        ensure!(fu_type.is_none(), "unfinished FU-A");
    }
    match kind {
        1..=23 => Ok(()),
        24 => {
            let mut body = &payload[1..];
            while !body.is_empty() {
                ensure!(body.len() >= 2, "truncated STAP-A length");
                let len = usize::from(u16::from_be_bytes([body[0], body[1]]));
                ensure!(len >= 2 && len <= body.len() - 2, "truncated STAP-A NAL");
                let header = body[2];
                ensure!(
                    header & 0x80 == 0 && (1..=23).contains(&(header & 31)),
                    "invalid STAP-A NAL type"
                );
                body = &body[2 + len..];
            }
            Ok(())
        }
        28 => {
            let nal = (payload[0] & 0x60) | (payload[1] & 31);
            let start = payload[1] & 0x80 != 0;
            let end = payload[1] & 0x40 != 0;
            ensure!(
                payload.len() > 2
                    && payload[1] & 0x20 == 0
                    && (1..=23).contains(&(nal & 31))
                    && !(start && end),
                "invalid FU-A header"
            );
            if start {
                ensure!(fu_type.is_none(), "duplicate FU-A start");
                *fu_type = Some(nal);
            } else {
                ensure!(*fu_type == Some(nal), "FU-A continuation without start");
            }
            if end {
                *fu_type = None;
            }
            Ok(())
        }
        _ => bail!("unsupported H.264 RTP packetization"),
    }
}

#[derive(Default)]
struct FrameBuilder {
    next_seq: Option<u16>,
    timestamp: Option<u32>,
    damaged: Option<u32>,
    h264: H264Packet,
    fu_type: Option<u8>,
    bytes: BytesMut,
    payload_len: usize,
}

impl FrameBuilder {
    fn forget_frame(&mut self) {
        self.timestamp = None;
        self.h264 = H264Packet::default();
        self.fu_type = None;
        self.bytes.clear();
        self.payload_len = 0;
    }

    fn push(&mut self, packet: Packet) -> Result<Option<ReceivedVideo>> {
        let ts = packet.header.timestamp;
        let seq = packet.header.sequence_number;
        if let Some(expected) = self.next_seq {
            let distance = seq.wrapping_sub(expected);
            // Ignore late/duplicate packets; never join fragments across a gap.
            if distance >= 0x8000 {
                return Ok(None);
            }
            if distance != 0 {
                self.next_seq = Some(seq.wrapping_add(1));
                self.damaged = Some(ts);
                self.forget_frame();
                bail!("RTP sequence gap");
            }
        }
        self.next_seq = Some(seq.wrapping_add(1));
        if self.damaged == Some(ts) {
            return Ok(None);
        }
        self.damaged = None;
        if self.timestamp.is_some_and(|current| current != ts) {
            self.damaged = Some(ts);
            self.forget_frame();
            bail!("RTP timestamp advanced without marker");
        }
        let result = self.append(packet);
        if result.is_err() {
            self.damaged = Some(ts);
            self.forget_frame();
        }
        result
    }

    fn append(&mut self, packet: Packet) -> Result<Option<ReceivedVideo>> {
        self.timestamp = Some(packet.header.timestamp);
        // Also bound fragments held internally by the depacketizer, not just
        // decoded NAL bytes. Account for added start codes after depacketizing.
        self.payload_len += packet.payload.len();
        ensure!(
            self.payload_len <= MAX_ACCESS_UNIT + 8192,
            "RTP frame too large"
        );
        checked_rtp(&packet.payload, &mut self.fu_type)?;
        let chunk = self.h264.depacketize(&packet.payload)?;
        ensure!(
            chunk.len() <= MAX_ACCESS_UNIT - self.bytes.len(),
            "access unit too large"
        );
        self.bytes.extend_from_slice(&chunk);
        if !packet.header.marker {
            return Ok(None);
        }
        ensure!(self.fu_type.is_none(), "RTP marker inside FU-A");
        let keyframe = is_keyframe(&self.bytes)?;
        let result = ReceivedVideo {
            annex_b: self.bytes.split().freeze(),
            rtp_timestamp: packet.header.timestamp,
            keyframe,
        };
        self.forget_frame();
        Ok(Some(result))
    }
}

pub struct H264Receiver {
    rx: mpsc::Receiver<ReceivedVideo>,
    reader: JoinHandle<()>,
    request: mpsc::Sender<()>,
}

impl H264Receiver {
    /// Attach from the authorized video peer's on_track callback. The
    /// bridge never negotiates another endpoint or captures media itself.
    pub fn attach(pc: Arc<RTCPeerConnection>, track: Arc<TrackRemote>) -> Result<Self> {
        ensure!(
            track.kind() == RTPCodecType::Video
                && track
                    .codec()
                    .capability
                    .mime_type
                    .eq_ignore_ascii_case(MIME_TYPE_H264),
            "expected an H.264 video track"
        );
        let ssrc = track.ssrc();
        let (tx, rx) = mpsc::channel(QUEUE);
        let (request, mut feedback) = mpsc::channel(1);
        let reader = tokio::spawn(async move {
            let mut frame = FrameBuilder::default();
            let mut need_idr = true;
            let mut last_pli: Option<Instant> = None;
            let mut buf = [0; 1500];
            'packets: loop {
                // Retain an in-flight read across feedback: dropping it after
                // it popped a packet could introduce a synthetic sequence gap.
                let mut pending = std::pin::pin!(track.read(&mut buf));
                let packet = loop {
                    tokio::select! {
                        biased;
                        signal = feedback.recv() => {
                            if signal.is_none() { break 'packets; }
                            need_idr = true;
                            ask_for_idr(&pc, ssrc, &mut last_pli).await;
                        }
                        packet = &mut pending => {
                            let Ok((packet, _)) = packet else { break 'packets; };
                            break packet;
                        }
                    }
                };
                let ask = match frame.push(packet) {
                    Ok(Some(unit)) if !need_idr || unit.keyframe => match tx.try_send(unit) {
                        Ok(()) => {
                            need_idr = false;
                            false
                        }
                        Err(mpsc::error::TrySendError::Full(_)) => {
                            need_idr = true;
                            true
                        }
                        Err(mpsc::error::TrySendError::Closed(_)) => break,
                    },
                    Ok(Some(_)) | Err(_) => {
                        need_idr = true;
                        true
                    }
                    Ok(None) => false,
                };
                if ask {
                    ask_for_idr(&pc, ssrc, &mut last_pli).await;
                }
            }
        });
        Ok(Self {
            rx,
            reader,
            request,
        })
    }

    pub async fn recv(&mut self) -> Option<ReceivedVideo> {
        self.rx.recv().await
    }

    /// Call on decoder failure; dependent pictures are suppressed until IDR.
    pub fn request_keyframe(&mut self) {
        while self.rx.try_recv().is_ok() {}
        let _ = self.request.try_send(());
    }
}

async fn ask_for_idr(pc: &RTCPeerConnection, ssrc: u32, last_pli: &mut Option<Instant>) {
    if last_pli.is_none_or(|sent| sent.elapsed() >= PLI_INTERVAL) {
        *last_pli = Some(Instant::now());
        let _ = pc
            .write_rtcp(&[Box::new(PictureLossIndication {
                sender_ssrc: 0,
                media_ssrc: ssrc,
            })])
            .await;
    }
}

impl Drop for H264Receiver {
    fn drop(&mut self) {
        self.reader.abort();
    }
}

/// Loopback-only diagnostics seam for invoking this bridge from a native codec
/// test. The first picture must be an IDR. RTP removes AUD/filler and
/// normalizes start codes, so compare decoded media (not raw container bytes).
#[doc(hidden)]
pub fn probe_h264_loopback(
    profile_level_id: &str,
    units: Vec<EncodedVideo>,
) -> Result<Vec<ReceivedVideo>> {
    ensure!(
        (1..=16).contains(&units.len()),
        "expected 1–16 probe access units"
    );
    let size = units
        .iter()
        .try_fold(0usize, |sum, u| sum.checked_add(u.annex_b.len()))
        .context("probe sample sizes overflow")?;
    ensure!(size <= 8 * 1024 * 1024, "probe samples exceed 8 MiB");
    ensure!(
        is_keyframe(&units[0].annex_b)?,
        "loopback must start with IDR"
    );
    Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?
        .block_on(async {
            timeout(Duration::from_secs(9), async {
                let (left, right, mut sender, mut rx) = localhost_pair(profile_level_id).await?;
                let result = async {
                    let mut units = units.into_iter();
                    ensure!(
                        sender.try_send(units.next().context("missing IDR")?)?,
                        "IDR not queued"
                    );
                    let mut receiver = rx.recv().await.context("receiver not attached")??;
                    let mut received =
                        vec![receiver.recv().await.context("missing first access unit")?];
                    for next in units {
                        ensure!(sender.try_send(next)?, "probe queue full");
                        received.push(receiver.recv().await.context("missing access unit")?);
                    }
                    Ok(received)
                }
                .await;
                let _ = left.close().await;
                let _ = right.close().await;
                result
            })
            .await
            .context("H.264 loopback timed out")?
        })
}

type ProbePair = (
    RTCPeerConnection,
    Arc<RTCPeerConnection>,
    H264Sender,
    mpsc::Receiver<Result<H264Receiver>>,
);

async fn localhost_pair(profile: &str) -> Result<ProbePair> {
    let mut settings = SettingEngine::default();
    settings.set_network_types(vec![NetworkType::Udp4]);
    settings.set_include_loopback_candidate(true);
    settings.set_ice_multicast_dns_mode(MulticastDnsMode::Disabled);
    settings.set_ip_filter(Box::new(|ip| ip == IpAddr::V4(Ipv4Addr::LOCALHOST)));
    let mut engine = MediaEngine::default();
    register_h264(&mut engine, profile, 102)?;
    let interceptor = register_default_interceptors(Registry::new(), &mut engine)?;
    let api = APIBuilder::new()
        .with_setting_engine(settings)
        .with_media_engine(engine)
        .with_interceptor_registry(interceptor)
        .build();
    let left = api.new_peer_connection(RTCConfiguration::default()).await?;
    let right = Arc::new(api.new_peer_connection(RTCConfiguration::default()).await?);
    let (tx, rx) = mpsc::channel(1);
    let weak_right = Arc::downgrade(&right);
    right.on_track(Box::new(move |track, _, _| {
        if let Some(right) = weak_right.upgrade() {
            let _ = tx.try_send(H264Receiver::attach(right, track));
        }
        Box::pin(async {})
    }));
    let sender = H264Sender::attach(&left, profile).await?;
    let control = left.create_data_channel("ready", None).await?;
    let (open_tx, mut open_rx) = mpsc::channel(1);
    control.on_open(Box::new(move || {
        Box::pin(async move {
            let _ = open_tx.try_send(());
        })
    }));
    exchange(&left, &right, true).await?;
    exchange(&right, &left, false).await?;
    ensure!(
        open_rx.recv().await.is_some(),
        "loopback control channel did not open"
    );
    for pc in [&left, right.as_ref()] {
        let pair = pc
            .sctp()
            .transport()
            .ice_transport()
            .get_selected_candidate_pair()
            .await
            .unwrap();
        ensure!(
            pair.local.address == "127.0.0.1" && pair.remote.address == "127.0.0.1",
            "unexpected ICE endpoints"
        );
    }
    Ok((left, right, sender, rx))
}

async fn exchange(from: &RTCPeerConnection, to: &RTCPeerConnection, offer: bool) -> Result<()> {
    let mut gathered = from.gathering_complete_promise().await;
    let description = if offer {
        from.create_offer(None).await?
    } else {
        from.create_answer(None).await?
    };
    from.set_local_description(description).await?;
    let _ = gathered.recv().await;
    to.set_remote_description(
        from.local_description()
            .await
            .context("loopback SDP unavailable")?,
    )
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::time::sleep;
    use webrtc::rtp::header::Header;

    fn test_idr() -> Bytes {
        // Not decodable; deterministic NAL structure exercises STAP-A and FU-A.
        let mut data = vec![
            0, 0, 0, 1, 0x67, 0x42, 0xe0, 0x1f, 0x80, 0, 0, 0, 1, 0x68, 0xba, 0x80, 0, 0, 0, 1,
            0x65,
        ];
        data.extend((0..2600).map(|n| 1 + (n % 251) as u8));
        data.into()
    }

    fn packet(seq: u16, ts: u32, marker: bool, payload: &'static [u8]) -> Packet {
        Packet {
            header: Header {
                sequence_number: seq,
                timestamp: ts,
                marker,
                ..Default::default()
            },
            payload: Bytes::from_static(payload),
        }
    }

    #[test]
    fn sender_backlog_requires_new_idr_after_dropping_a_picture() -> Result<()> {
        Builder::new_current_thread()
            .enable_all()
            .build()?
            .block_on(async {
                let (tx, mut rx) = mpsc::channel(QUEUE);
                // Deliberately do not consume from the bounded queue until full.
                let mut sender = H264Sender {
                    tx,
                    writer: tokio::spawn(std::future::pending()),
                    feedback: tokio::spawn(std::future::pending()),
                    requested: Arc::new(AtomicBool::new(true)),
                    needs_keyframe: true,
                };
                let idr = test_idr();
                let delta = Bytes::from_static(&[0, 0, 1, 0x41, 1, 2]);
                let sample = |annex_b| EncodedVideo {
                    annex_b,
                    duration: Duration::from_millis(17),
                };
                assert!(sender.take_keyframe_request());
                assert!(sender.try_send(sample(idr.clone()))?);
                assert!(sender.try_send(sample(delta.clone()))?);
                assert!(!sender.try_send(sample(delta.clone()))?);
                assert!(sender.take_keyframe_request());
                assert_eq!(rx.recv().await.unwrap().annex_b, idr);
                assert_eq!(rx.recv().await.unwrap().annex_b, delta);
                assert!(!sender.try_send(sample(delta.clone()))?);
                assert!(sender.try_send(sample(idr.clone()))?);
                assert!(sender.try_send(sample(delta))?);
                Ok(())
            })
    }

    #[test]
    fn assembler_drops_incomplete_timestamps_and_rejects_truncated_aggregation() -> Result<()> {
        let mut builder = FrameBuilder::default();
        let param = &[0x78, 0, 3, 0x67, 1, 2, 0, 3, 0x68, 3, 4];
        let start = &[0x7c, 0x85, 5, 6];
        let end = &[0x7c, 0x45, 7, 8];
        assert!(builder.push(packet(65533, 100, false, param))?.is_none());
        assert!(builder.push(packet(65534, 100, false, start))?.is_none());
        assert!(builder.push(packet(0, 100, true, end)).is_err());
        assert!(builder.push(packet(65535, 100, true, end))?.is_none()); // late
        assert!(builder.push(packet(1, 200, false, param))?.is_none());
        assert!(builder.push(packet(2, 200, false, start))?.is_none());
        let good = builder.push(packet(3, 200, true, end))?.unwrap();
        assert!(good.keyframe);
        assert_eq!(good.rtp_timestamp, 200);
        assert_eq!(
            good.annex_b.as_ref(),
            &[0, 0, 0, 1, 0x67, 1, 2, 0, 0, 0, 1, 0x68, 3, 4, 0, 0, 0, 1, 0x65, 5, 6, 7, 8],
        );
        assert!(builder
            .push(packet(4, 300, true, &[0x78, 0, 3, 0x67, 1, 2, 0]))
            .is_err());
        assert!(builder
            .push(packet(5, 400, true, &[0x7c, 0x45, 7, 8]))
            .is_err());
        assert!(builder.push(packet(6, 500, true, &[0x65, 1, 2])).is_err());
        let delta = builder.push(packet(7, 600, true, &[0x41, 1, 2]))?.unwrap();
        assert!(!delta.keyframe);
        Ok(())
    }

    #[test]
    fn isolated_codec_adapter_round_trips_multiple_units_in_order() -> Result<()> {
        let idr = test_idr();
        let delta = Bytes::from_static(&[0, 0, 0, 1, 0x41, 0x80, 0x55]);
        let received = probe_h264_loopback(
            "42e01f",
            [idr.clone(), delta.clone()]
                .into_iter()
                .map(|annex_b| EncodedVideo {
                    annex_b,
                    duration: Duration::from_millis(10),
                })
                .collect(),
        )?;
        assert_eq!(received.len(), 2);
        assert!(received[0].keyframe && !received[1].keyframe);
        assert_eq!(received[0].annex_b, idr);
        assert_eq!(received[1].annex_b, delta);
        assert_eq!(
            received[1]
                .rtp_timestamp
                .wrapping_sub(received[0].rtp_timestamp),
            900
        );
        Ok(())
    }

    #[test]
    fn h264_track_loopback_receives_annex_b_and_delivers_pli_to_sender() -> Result<()> {
        Builder::new_multi_thread()
            .enable_all()
            .build()?
            .block_on(async {
                timeout(Duration::from_secs(9), async {
                    let (left, right, mut sender, mut rx) = localhost_pair("42e01f").await?;
                    let idr = test_idr();
                    let delta = Bytes::from_static(&[0, 0, 0, 1, 0x41, 1, 2]);
                    let send = |annex_b| EncodedVideo {
                        annex_b,
                        duration: Duration::from_millis(20),
                    };
                    assert!(sender.take_keyframe_request());
                    assert!(!sender.try_send(send(delta.clone()))?);
                    assert!(sender.try_send(send(idr.clone()))?);
                    let mut receiver = rx.recv().await.unwrap()?;
                    let initial = receiver.recv().await.unwrap();
                    assert!(initial.keyframe);
                    assert_eq!(initial.annex_b, idr);
                    receiver.request_keyframe();
                    while !sender.take_keyframe_request() {
                        sleep(Duration::from_millis(5)).await;
                    }
                    assert!(sender.try_send(send(delta))?);
                    assert!(timeout(Duration::from_millis(70), receiver.recv())
                        .await
                        .is_err());
                    assert!(sender.try_send(send(idr.clone()))?);
                    let recovery = receiver.recv().await.unwrap();
                    assert!(recovery.keyframe);
                    assert_eq!(recovery.annex_b, idr);
                    assert_eq!(
                        recovery.rtp_timestamp.wrapping_sub(initial.rtp_timestamp),
                        2 * 1800
                    );
                    left.close().await?;
                    right.close().await?;
                    Ok(())
                })
                .await?
            })
    }
}
