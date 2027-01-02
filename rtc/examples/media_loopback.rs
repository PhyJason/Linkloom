//! Isolated media transport probe: synthetic H.264/Opus RTP, plus an echo on a
//! separate DataChannel on the same peer connection. Does not capture, decode
//! or play any media. Both peers and signaling are confined to this process;
//! ICE sockets use only 127.0.0.1. No Linkloom session policy is changed.
//!
//! cargo run --locked --manifest-path rtc/Cargo.toml --example media_loopback
//! Append `-- path.h264` for the first AUD-delimited IDR picture from an
//! Annex B WindowsH264Loopback probe fixture (SPS/PPS + one or more IDR slices).

use anyhow::{bail, ensure, Context, Result};
use bytes::Bytes;
use std::{
    ffi::OsString,
    fs::File,
    io::Read,
    net::{IpAddr, Ipv4Addr},
    sync::Arc,
    time::Duration,
};
use tokio::{
    sync::mpsc::{self, Receiver},
    time::{sleep, timeout},
};
use webrtc::{
    api::{
        interceptor_registry::register_default_interceptors,
        media_engine::{MediaEngine, MIME_TYPE_H264, MIME_TYPE_OPUS},
        setting_engine::SettingEngine,
        APIBuilder,
    },
    ice::{mdns::MulticastDnsMode, network_type::NetworkType},
    interceptor::registry::Registry,
    media::Sample,
    peer_connection::{configuration::RTCConfiguration, RTCPeerConnection},
    rtcp::payload_feedbacks::picture_loss_indication::PictureLossIndication,
    rtp::{
        codecs::{h264::H264Packet, opus::OpusPacket},
        packetizer::Depacketizer,
    },
    rtp_transceiver::rtp_codec::{RTCRtpCodecCapability, RTCRtpCodecParameters, RTPCodecType},
    track::{
        track_local::track_local_static_sample::TrackLocalStaticSample, track_remote::TrackRemote,
    },
};

const START: [u8; 4] = [0, 0, 0, 1];
// RFC 6716-style Opus silence packet; verified for byte transport only.
const OPUS: [u8; 3] = [0xf8, 0xff, 0xfe];
const LABEL: &str = "media-loopback-control";
const REQUEST: &str = "control request";
const REPLY: &str = "control reply";
const MAX_FIXTURE: usize = 512 * 1024;

fn annex_b_nals(bytes: &[u8]) -> Vec<&[u8]> {
    let mut nals = Vec::new();
    let mut start = 0;
    let mut seen = false;
    let mut i = 0;
    while i + 3 <= bytes.len() {
        let n = if bytes[i..].starts_with(&START) {
            4
        } else if bytes[i..].starts_with(&[0, 0, 1]) {
            3
        } else {
            i += 1;
            continue;
        };
        if seen && start < i {
            nals.push(&bytes[start..i]);
        }
        seen = true;
        i += n;
        start = i;
    }
    if seen && start < bytes.len() {
        nals.push(&bytes[start..]);
    }
    nals
}

fn h264_input(arg: Option<OsString>) -> Result<(Bytes, String, &'static str)> {
    let Some(path) = arg else {
        // A deterministic, deliberately non-decodable NAL forces multiple RTP
        // fragments and tests reassembly even if the real fixture is absent.
        let mut data = START.to_vec();
        data.push(0x65);
        data.extend((0..2600).map(|n| 1 + (n % 251) as u8));
        return Ok((data.into(), "42e01f".into(), "synthetic packet only"));
    };
    let mut data = Vec::new();
    File::open(path)
        .context("open Annex B fixture")?
        .take((MAX_FIXTURE + 1) as u64)
        .read_to_end(&mut data)?;
    ensure!(data.len() <= MAX_FIXTURE, "fixture exceeds {MAX_FIXTURE} B");
    let nals = annex_b_nals(&data);
    let kind = |n: &[u8]| n[0] & 31;
    let start = nals
        .iter()
        .position(|n| kind(n) == 9)
        .context("fixture needs an access-unit delimiter")?;
    let nals = &nals[start + 1..];
    let end = nals.iter().position(|n| kind(n) == 9).unwrap_or(nals.len());
    let nals = &nals[..end];
    let sps = nals.first().filter(|n| kind(n) == 7 && n.len() >= 4);
    let Some(sps) = sps else {
        bail!("expected SPS at start of the first picture");
    };
    ensure!(
        nals.get(1).is_some_and(|n| kind(n) == 8)
            && nals.iter().any(|n| kind(n) == 5)
            && nals.iter().skip(2).all(|n| matches!(kind(n), 5 | 6)),
        "expected SPS, PPS, optional SEI and IDR slices"
    );
    let mut access_unit = Vec::new();
    for nal in nals {
        access_unit.extend_from_slice(&START);
        access_unit.extend_from_slice(nal);
    }
    let profile = format!("{:02x}{:02x}{:02x}", sps[1], sps[2], sps[3]);
    Ok((access_unit.into(), profile, "supplied Annex B keyframe"))
}

async fn offer_to(from: &RTCPeerConnection, to: &RTCPeerConnection, offer: bool) -> Result<()> {
    let mut gather = from.gathering_complete_promise().await;
    let desc = if offer {
        from.create_offer(None).await?
    } else {
        from.create_answer(None).await?
    };
    from.set_local_description(desc).await?;
    let _ = gather.recv().await;
    to.set_remote_description(from.local_description().await.context("SDP missing")?)
        .await?;
    Ok(())
}

async fn receive_h264(track: Arc<TrackRemote>, expected: Bytes) -> Result<usize> {
    ensure!(
        track.codec().capability.mime_type == MIME_TYPE_H264,
        "negotiated video codec mismatch"
    );
    let mut expected_seq = None;
    let mut timestamp = None;
    let mut depacketizer = H264Packet::default();
    let mut received = Vec::new();
    let max_packets = expected.len().div_ceil(500) + 16;
    for count in 1..=max_packets {
        let (packet, _) = track.read_rtp().await.context("read H.264 RTP")?;
        ensure!(
            expected_seq.is_none_or(|seq| packet.header.sequence_number == seq)
                && timestamp.is_none_or(|ts| packet.header.timestamp == ts),
            "unexpected H.264 sequence number or timestamp within picture"
        );
        expected_seq = Some(packet.header.sequence_number.wrapping_add(1));
        timestamp = Some(packet.header.timestamp);
        received.extend_from_slice(&depacketizer.depacketize(&packet.payload)?);
        ensure!(received.len() <= expected.len(), "too much H.264 payload");
        if packet.header.marker {
            ensure!(received == expected, "reassembled H.264 bytes differ");
            return Ok(count);
        }
    }
    bail!("the H.264 picture did not end within its expected packet budget")
}

async fn receive_opus(track: Arc<TrackRemote>) -> Result<usize> {
    ensure!(
        track.codec().capability.mime_type == MIME_TYPE_OPUS,
        "negotiated audio codec mismatch"
    );
    let mut expected_ts = None;
    for _ in 0..3 {
        let (packet, _) = track.read_rtp().await.context("read Opus RTP")?;
        let timestamp = packet.header.timestamp;
        ensure!(
            expected_ts.is_none_or(|ts| timestamp == ts),
            "Opus RTP clock is not advancing by 960 samples at 48 kHz"
        );
        expected_ts = Some(timestamp.wrapping_add(960));
        ensure!(
            OpusPacket.depacketize(&packet.payload)? == OPUS.as_slice(),
            "Opus payload differs"
        );
    }
    Ok(3)
}

async fn expect_signal<T>(mut rx: Receiver<T>, name: &str) -> Result<T> {
    rx.recv().await.with_context(|| format!("no {name}"))
}

async fn probe(input: Bytes, profile: String, source: &str) -> Result<()> {
    let mut settings = SettingEngine::default();
    settings.set_network_types(vec![NetworkType::Udp4]);
    settings.set_ice_multicast_dns_mode(MulticastDnsMode::Disabled);
    settings.set_include_loopback_candidate(true);
    settings.set_ip_filter(Box::new(|ip| ip == IpAddr::V4(Ipv4Addr::LOCALHOST)));
    let h264 = RTCRtpCodecCapability {
        mime_type: MIME_TYPE_H264.into(),
        clock_rate: 90000,
        sdp_fmtp_line: format!(
            "level-asymmetry-allowed=1;packetization-mode=1;profile-level-id={profile}"
        ),
        ..Default::default()
    };
    let opus = RTCRtpCodecCapability {
        mime_type: MIME_TYPE_OPUS.into(),
        clock_rate: 48000,
        channels: 2,
        ..Default::default()
    };
    let mut media = MediaEngine::default();
    for (capability, payload_type, kind) in [
        (h264.clone(), 102, RTPCodecType::Video),
        (opus.clone(), 111, RTPCodecType::Audio),
    ] {
        media.register_codec(
            RTCRtpCodecParameters {
                capability,
                payload_type,
                ..Default::default()
            },
            kind,
        )?;
    }
    let registry = register_default_interceptors(Registry::new(), &mut media)?;
    let api = APIBuilder::new()
        .with_setting_engine(settings)
        .with_media_engine(media)
        .with_interceptor_registry(registry)
        .build();
    let tx = Arc::new(api.new_peer_connection(RTCConfiguration::default()).await?);
    let rx = Arc::new(api.new_peer_connection(RTCConfiguration::default()).await?);
    let control = tx.create_data_channel(LABEL, None).await?;
    let (ready_send, ready) = mpsc::channel(1);
    control.on_open(Box::new(move || {
        Box::pin(async move {
            let _ = ready_send.try_send(());
        })
    }));
    let (reply_send, reply) = mpsc::channel(1);
    control.on_message(Box::new(move |msg| {
        let _ = reply_send.try_send(msg.data);
        Box::pin(async {})
    }));
    rx.on_data_channel(Box::new(|dc| {
        Box::pin(async move {
            if dc.label() == LABEL {
                let sink = Arc::downgrade(&dc);
                dc.on_message(Box::new(move |msg| {
                    let sink = sink.clone();
                    Box::pin(async move {
                        if msg.data == REQUEST.as_bytes() {
                            if let Some(sink) = sink.upgrade() {
                                let _ = sink.send_text(REPLY).await;
                            }
                        }
                    })
                }));
            }
        })
    }));
    let (frames_send, mut frames) = mpsc::channel(2);
    let expected = input.clone();
    let weak_rx = Arc::downgrade(&rx);
    rx.on_track(Box::new(move |track, _, _| {
        let frames_send = frames_send.clone();
        let expected = expected.clone();
        let kind = track.kind();
        let receiver_pc = weak_rx.clone();
        tokio::spawn(async move {
            let result = match kind {
                RTPCodecType::Video => async {
                    let ssrc = track.ssrc();
                    let count = receive_h264(track, expected).await?;
                    let pc = receiver_pc.upgrade().context("receiver closed")?;
                    pc.write_rtcp(&[Box::new(PictureLossIndication {
                        sender_ssrc: 0,
                        media_ssrc: ssrc,
                    })]).await?;
                    Ok(count)
                }.await,
                RTPCodecType::Audio => receive_opus(track).await,
                _ => Err(anyhow::anyhow!("unexpected RTP track")),
            };
            let _ = frames_send.send((kind, result)).await;
        });
        Box::pin(async {})
    }));
    let video = Arc::new(TrackLocalStaticSample::new(
        h264,
        "video".into(),
        "probe".into(),
    ));
    let audio = Arc::new(TrackLocalStaticSample::new(
        opus,
        "audio".into(),
        "probe".into(),
    ));
    let (pli_tx, pli_rx) = mpsc::channel(1);
    let sender = tx.add_track(video.clone()).await?;
    let expected_ssrc = sender.get_parameters().await.encodings[0].ssrc;
    let video_feedback = tokio::spawn(async move {
        while let Ok((packets, _)) = sender.read_rtcp().await {
            for packet in packets {
                if let Some(pli) = packet.as_any().downcast_ref::<PictureLossIndication>() {
                    let _ = pli_tx.try_send(pli.media_ssrc);
                }
            }
        }
    });
    let sender = tx.add_track(audio.clone()).await?;
    tokio::spawn(async move { while sender.read_rtcp().await.is_ok() {} });
    offer_to(&tx, &rx, true).await?;
    offer_to(&rx, &tx, false).await?;
    expect_signal(ready, "open control channel").await?;
    for pc in [&tx, &rx] {
        let pair = pc
            .sctp()
            .transport()
            .ice_transport()
            .get_selected_candidate_pair()
            .await
            .context("no selected ICE pair")?;
        ensure!(
            pair.local.address == "127.0.0.1" && pair.remote.address == "127.0.0.1",
            "ICE path is not confined to loopback"
        );
    }
    control.send_text(REQUEST).await?;
    let duration = Duration::from_millis(20);
    for i in 0..8 {
        if i == 0 {
            video
                .write_sample(&Sample {
                    data: input.clone(),
                    duration,
                    ..Default::default()
                })
                .await?;
        }
        audio
            .write_sample(&Sample {
                data: Bytes::from_static(&OPUS),
                duration,
                ..Default::default()
            })
            .await?;
        sleep(duration).await;
    }
    ensure!(
        expect_signal(reply, "control echo").await? == REPLY.as_bytes(),
        "control payload differs"
    );
    let mut video_count = None;
    let mut audio_count = None;
    for _ in 0..2 {
        let (kind, count) = frames
            .recv()
            .await
            .context("media receipt channel closed")?;
        match kind {
            RTPCodecType::Video => video_count = Some(count?),
            RTPCodecType::Audio => audio_count = Some(count?),
            _ => bail!("unexpected RTP track"),
        }
    }
    let packet_count = video_count.context("H.264 not received")?;
    let audio_packets = audio_count.context("Opus not received")?;
    ensure!(expect_signal(pli_rx, "video keyframe feedback").await? == expected_ssrc,
        "PLI did not target the sending video track");
    video_feedback.abort();
    tx.close().await?;
    rx.close().await?;
    println!("127.0.0.1: H.264 {packet_count} RTP packets -> {} exact Annex B bytes ({source}); Opus {audio_packets} exact 20 ms RTP packets; DataChannel echo and RTCP PLI passed", input.len());
    Ok(())
}

fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let arg = args.next();
    ensure!(
        args.next().is_none(),
        "usage: media_loopback [aud-delimited-annex-b.h264]"
    );
    let (input, profile, source) = h264_input(arg)?;
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?
        .block_on(async {
            timeout(Duration::from_secs(7), probe(input, profile, source))
                .await
                .context("WebRTC media loopback timed out")?
        })
}
