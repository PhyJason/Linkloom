//! Pairing-bound WebRTC DataChannel for Linkloom. Exchange these descriptions
//! only through the existing authenticated pairing. The reliable ordered
//! byte stream carries the existing session protocol, not a media track.

pub mod media_track;

use anyhow::{ensure, Context, Result};
use bytes::Bytes;
use std::{
    future::Future,
    io::{self, Read, Write},
    net::{IpAddr, Ipv4Addr},
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    runtime::{Builder, Runtime},
    sync::{oneshot, watch},
    task::JoinHandle,
    time::{sleep, timeout, timeout_at},
};
use webrtc::{
    api::{setting_engine::SettingEngine, APIBuilder},
    data::data_channel::DataChannel,
    data_channel::data_channel_init::RTCDataChannelInit,
    ice::{
        candidate::{candidate_base::unmarshal_candidate, Candidate, CandidateType},
        mdns::MulticastDnsMode,
        network_type::NetworkType,
    },
    peer_connection::{
        configuration::RTCConfiguration, sdp::session_description::RTCSessionDescription,
        RTCPeerConnection,
    },
};

pub const MAX_SDP_BYTES: usize = 4096;
const MESSAGE_BYTES: usize = 16 * 1024;
const SEND_BUFFER: usize = 128 * 1024;
const IO_DEADLINE: Duration = Duration::from_secs(6);
const CLOSE_DEADLINE: Duration = Duration::from_millis(350);

/// Whether the connector can use these endpoints from an existing paired TCP
/// socket. It neither discovers a third endpoint nor accepts a URL from SDP.
pub(crate) fn eligible(local: Ipv4Addr, remote: Ipv4Addr) -> bool {
    let private = |ip: Ipv4Addr| {
        let [a, b, ..] = ip.octets();
        ip.is_private() || ip.is_link_local() || (a == 100 && (64..=127).contains(&b))
    };
    (local.is_loopback() && remote.is_loopback()) || (private(local) && private(remote))
}

fn checked_description(
    raw: &str,
    expected: Ipv4Addr,
    offer: bool,
) -> Result<RTCSessionDescription> {
    ensure!(
        !raw.is_empty() && raw.len() <= MAX_SDP_BYTES,
        "WebRTC SDP length outside bounds"
    );
    let parsed = if offer {
        RTCSessionDescription::offer(raw.to_owned())
    } else {
        RTCSessionDescription::answer(raw.to_owned())
    }
    .context("invalid WebRTC SDP")?;
    let sdp = parsed.unmarshal()?;
    ensure!(
        sdp.media_descriptions.len() == 1,
        "expected one data section"
    );
    let media = &sdp.media_descriptions[0];
    ensure!(
        media.media_name.media == "application"
            && media.media_name.protos == ["UDP", "DTLS", "SCTP"]
            && media.media_name.formats == ["webrtc-datachannel"],
        "not a WebRTC data-only description"
    );
    let mut count = 0;
    for attribute in sdp.attributes.iter().chain(&media.attributes) {
        if attribute.key == "candidate" {
            let value = attribute.value.as_deref().context("empty ICE candidate")?;
            let candidate = unmarshal_candidate(value)?;
            ensure!(
                candidate.address().parse::<Ipv4Addr>()? == expected
                    && candidate.network_type() == NetworkType::Udp4
                    && candidate.candidate_type() == CandidateType::Host
                    && candidate.port() != 0
                    && (1..=2).contains(&candidate.component()),
                "ICE candidate does not belong to the paired endpoint"
            );
            count += 1;
        }
    }
    ensure!((1..=4).contains(&count), "unexpected ICE candidate count");
    Ok(parsed)
}

fn until<T>(
    runtime: &Runtime,
    deadline: Instant,
    future: impl Future<Output = Result<T>>,
) -> Result<T> {
    ensure!(Instant::now() < deadline, "WebRTC signaling deadline");
    runtime.block_on(async {
        timeout_at(deadline.into(), future)
            .await
            .context("WebRTC signaling deadline")?
    })
}

struct Peer {
    runtime: Runtime,
    conn: Arc<RTCPeerConnection>,
    ready: Option<oneshot::Receiver<Result<Arc<DataChannel>>>>,
    stop: watch::Sender<bool>,
    shutdown: JoinHandle<()>,
    local: Ipv4Addr,
    remote: Ipv4Addr,
}

impl Peer {
    fn new(local: Ipv4Addr, remote: Ipv4Addr, deadline: Instant) -> Result<Self> {
        ensure!(
            eligible(local, remote),
            "WebRTC only uses a paired local IPv4 endpoint"
        );
        ensure!(Instant::now() < deadline, "WebRTC signaling deadline");
        let runtime = Builder::new_multi_thread()
            .worker_threads(1)
            .thread_name("linkloom-webrtc")
            .enable_all()
            .build()?;
        let (conn, ready) = until(&runtime, deadline, async {
            let mut settings = SettingEngine::default();
            settings.detach_data_channels();
            settings.set_network_types(vec![NetworkType::Udp4]);
            settings.set_ice_multicast_dns_mode(MulticastDnsMode::Disabled);
            settings.set_ip_filter(Box::new(move |ip| ip == IpAddr::V4(local)));
            settings.set_include_loopback_candidate(local.is_loopback());
            settings.set_sctp_max_message_size_can_receive(MESSAGE_BYTES as u32);
            let api = APIBuilder::new().with_setting_engine(settings).build();
            let conn = Arc::new(api.new_peer_connection(RTCConfiguration::default()).await?);
            let channel = conn
                .create_data_channel(
                    "linkloom-session-v1",
                    Some(RTCDataChannelInit {
                        ordered: Some(true),
                        negotiated: Some(0),
                        ..Default::default()
                    }),
                )
                .await?;
            let channel = Arc::downgrade(&channel);
            let (send, ready) = oneshot::channel();
            channel
                .upgrade()
                .context("data channel closed")?
                .on_open(Box::new(move || {
                    Box::pin(async move {
                        let raw = async {
                            Ok(channel
                                .upgrade()
                                .context("data channel closed")?
                                .detach()
                                .await?)
                        }
                        .await;
                        let _ = send.send(raw);
                    })
                }));
            Ok((conn, ready))
        })?;
        let (stop, mut closed) = watch::channel(false);
        let pc = conn.clone();
        let shutdown = runtime.spawn(async move {
            let _ = closed.wait_for(|v| *v).await;
            let _ = pc.close().await;
        });
        Ok(Self {
            runtime,
            conn,
            ready: Some(ready),
            stop,
            shutdown,
            local,
            remote,
        })
    }

    fn description(
        &self,
        received: Option<RTCSessionDescription>,
        deadline: Instant,
    ) -> Result<String> {
        until(&self.runtime, deadline, async {
            let answer = received.is_some();
            if let Some(remote) = received {
                self.conn.set_remote_description(remote).await?;
            }
            let desc = if answer {
                self.conn.create_answer(None).await?
            } else {
                self.conn.create_offer(None).await?
            };
            let mut gathered = self.conn.gathering_complete_promise().await;
            self.conn.set_local_description(desc).await?;
            let _ = gathered.recv().await;
            let local = self
                .conn
                .local_description()
                .await
                .context("missing local WebRTC SDP")?;
            checked_description(&local.sdp, self.local, !answer)?;
            Ok(local.sdp)
        })
    }

    fn connect(
        mut self,
        received: Option<RTCSessionDescription>,
        deadline: Instant,
    ) -> Result<Path> {
        let ready = self
            .ready
            .take()
            .context("WebRTC negotiation already consumed")?;
        let raw = until(&self.runtime, deadline, async {
            if let Some(remote) = received {
                self.conn.set_remote_description(remote).await?;
            }
            let raw = ready.await.context("data channel did not open")??;
            let pair = self
                .conn
                .sctp()
                .transport()
                .ice_transport()
                .get_selected_candidate_pair()
                .await
                .context("WebRTC is connected without an ICE candidate pair")?;
            ensure!(
                pair.local.address.parse::<Ipv4Addr>()? == self.local
                    && pair.remote.address.parse::<Ipv4Addr>()? == self.remote,
                "selected ICE path differs from the paired endpoints"
            );
            Ok(raw)
        })?;
        Ok(Path {
            peer: Arc::new(self),
            raw,
        })
    }
}

impl Drop for Peer {
    fn drop(&mut self) {
        self.stop.send_replace(true);
        self.runtime.block_on(async {
            let _ = timeout(CLOSE_DEADLINE, &mut self.shutdown).await;
        });
    }
}

pub struct Offer {
    peer: Peer,
    sdp: String,
}
impl Offer {
    /// Blocking operation. `local` and `remote` come from the paired TCP socket.
    pub fn new(local: Ipv4Addr, remote: Ipv4Addr, deadline: Instant) -> Result<Self> {
        let peer = Peer::new(local, remote, deadline)?;
        let sdp = peer.description(None, deadline)?;
        Ok(Self { peer, sdp })
    }

    pub fn sdp(&self) -> &str {
        &self.sdp
    }

    pub fn connect(self, answer: &str, deadline: Instant) -> Result<Path> {
        let remote = checked_description(answer, self.peer.remote, false)?;
        self.peer.connect(Some(remote), deadline)
    }
}

pub struct Answer {
    peer: Peer,
    sdp: String,
}
impl Answer {
    pub fn new(local: Ipv4Addr, remote: Ipv4Addr, offer: &str, deadline: Instant) -> Result<Self> {
        ensure!(
            eligible(local, remote),
            "WebRTC only uses a paired local IPv4 endpoint"
        );
        let received = checked_description(offer, remote, true)?;
        let peer = Peer::new(local, remote, deadline)?;
        let sdp = peer.description(Some(received), deadline)?;
        Ok(Self { peer, sdp })
    }

    pub fn sdp(&self) -> &str {
        &self.sdp
    }

    pub fn connect(self, deadline: Instant) -> Result<Path> {
        self.peer.connect(None, deadline)
    }
}

pub struct Path {
    peer: Arc<Peer>,
    raw: Arc<DataChannel>,
}
impl Path {
    /// Blocking worker API; don't call from inside another Tokio runtime.
    pub fn split(self) -> (Reader, Writer, Close) {
        (
            Reader {
                peer: self.peer.clone(),
                raw: self.raw.clone(),
                buffer: Box::new([0; MESSAGE_BYTES]),
                from: 0,
                to: 0,
            },
            Writer {
                peer: self.peer.clone(),
                raw: self.raw,
            },
            Close(self.peer),
        )
    }
}

#[derive(Clone)]
pub struct Close(Arc<Peer>);
impl Close {
    pub fn close(&self) {
        self.0.stop.send_replace(true);
    }
}

async fn io_until<T>(
    mut stop: watch::Receiver<bool>,
    future: impl Future<Output = io::Result<T>>,
) -> io::Result<T> {
    tokio::select! {
        biased;
        _ = stop.wait_for(|v| *v) => Err(io::Error::from(io::ErrorKind::ConnectionAborted)),
        result = timeout(IO_DEADLINE, future) => result
            .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))?,
    }
}

pub struct Reader {
    peer: Arc<Peer>,
    raw: Arc<DataChannel>,
    buffer: Box<[u8; MESSAGE_BYTES]>,
    from: usize,
    to: usize,
}

impl Read for Reader {
    fn read(&mut self, dst: &mut [u8]) -> io::Result<usize> {
        if dst.is_empty() {
            return Ok(0);
        }
        if *self.peer.stop.borrow() {
            return Err(io::Error::from(io::ErrorKind::ConnectionAborted));
        }
        if self.from == self.to {
            let message =
                self.peer
                    .runtime
                    .block_on(io_until(self.peer.stop.subscribe(), async {
                        self.raw
                            .read_message(self.buffer.as_mut())
                            .await
                            .map_err(io::Error::other)
                    }))?;
            let Some((n, is_text)) = message else {
                return Ok(0);
            };
            if is_text || n == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "expected binary stream data",
                ));
            }
            self.from = 0;
            self.to = n;
        }
        let n = (self.to - self.from).min(dst.len());
        dst[..n].copy_from_slice(&self.buffer[self.from..self.from + n]);
        self.from += n;
        Ok(n)
    }
}

pub struct Writer {
    peer: Arc<Peer>,
    raw: Arc<DataChannel>,
}
impl Write for Writer {
    fn write(&mut self, src: &[u8]) -> io::Result<usize> {
        if src.is_empty() {
            return Ok(0);
        }
        let n = MESSAGE_BYTES.min(src.len());
        self.peer
            .runtime
            .block_on(io_until(self.peer.stop.subscribe(), async {
                // The single blocking writer limits data queued in SCTP, rather
                // than letting large file transfers grow an unbounded queue.
                while self.raw.buffered_amount() > SEND_BUFFER - n {
                    sleep(Duration::from_millis(5)).await;
                }
                self.raw
                    .write(&Bytes::copy_from_slice(&src[..n]))
                    .await
                    .map_err(io::Error::other)
            }))
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::mpsc, thread};

    #[test]
    fn ordered_bidirectional_loopback_and_close() -> Result<()> {
        let deadline = Instant::now() + Duration::from_secs(8);
        let host = Ipv4Addr::LOCALHOST;
        let offer = Offer::new(host, host, deadline)?;
        let answer = Answer::new(host, host, offer.sdp(), deadline)?;
        let desc = answer.sdp().to_owned();
        let accept = thread::spawn(move || answer.connect(deadline));
        let (mut a_read, mut a_write, a_close) = offer.connect(&desc, deadline)?.split();
        let (mut b_read, mut b_write, b_close) = accept.join().unwrap()?.split();

        let bytes: Vec<u8> = (0..(3 * MESSAGE_BYTES + 123))
            .map(|i| (i % 251) as u8)
            .collect();
        a_write.write_all(&bytes)?;
        let mut data = vec![0; bytes.len()];
        for chunk in data.chunks_mut(29) {
            b_read.read_exact(chunk)?;
        }
        assert_eq!(data, bytes);
        b_write.write_all(b"hello")?;
        let mut echo = [0; 5];
        a_read.read_exact(&mut echo)?;
        assert_eq!(&echo, b"hello");

        let (done, wait) = mpsc::channel();
        let read = thread::spawn(move || {
            done.send(a_read.read(&mut [0; 1]).map_err(|err| err.kind()))
                .unwrap();
        });
        a_close.close();
        assert_eq!(
            wait.recv_timeout(Duration::from_secs(2))?,
            Err(io::ErrorKind::ConnectionAborted)
        );
        assert_eq!(
            a_write.write(b"x").unwrap_err().kind(),
            io::ErrorKind::ConnectionAborted
        );
        read.join().unwrap();
        b_close.close();
        Ok(())
    }

    #[test]
    fn restricts_descriptions_and_deadlines() -> Result<()> {
        let host = Ipv4Addr::LOCALHOST;
        let deadline = Instant::now() + Duration::from_secs(8);
        assert!(Offer::new(host, host, Instant::now()).is_err());
        assert!(Offer::new(host, Ipv4Addr::new(198, 51, 100, 1), deadline).is_err());
        let offer = Offer::new(host, host, deadline)?;
        assert!(checked_description(offer.sdp(), Ipv4Addr::new(127, 0, 0, 2), true).is_err());
        assert!(checked_description(&"A".repeat(MAX_SDP_BYTES + 1), host, true).is_err());
        Ok(())
    }
}
