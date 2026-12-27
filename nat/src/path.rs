//! Reliable UDP stream with mutually authenticated QUIC/TLS.
use crate::udp::{self, Role, Scope};
use anyhow::{bail, ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD_NO_PAD, Engine};
use quinn::{
    crypto::rustls::{QuicClientConfig, QuicServerConfig},
    ClientConfig, Connection, Endpoint, EndpointConfig, RecvStream, SendStream, ServerConfig,
    TransportConfig,
};
use rustls::{
    pki_types::{CertificateDer, PrivatePkcs8KeyDer},
    server::WebPkiClientVerifier,
    RootCertStore,
};
use serde::{Deserialize, Serialize};
use std::{
    fmt,
    io::{self, Read, Write},
    net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};

const NAME: &str = "quic.linkloom.invalid";
const ALPN: &[u8] = b"linkloom/quic-stream/1";
const START: &[u8] = b"LL-Q/1 INIT";
const READY: &[u8] = b"LL-Q/1 READY";
const QUIC_DEADLINE: Duration = Duration::from_secs(5);
const IO_DEADLINE: Duration = Duration::from_secs(6);

/// Exchange only over an independently peer-verified encrypted channel.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Offer {
    candidate: SocketAddrV4,
    certificate: String,
}
impl fmt::Debug for Offer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Offer { [redacted] }")
    }
}

pub struct Prepared {
    scope: Scope,
    socket: UdpSocket,
    cert: CertificateDer<'static>,
    key: PrivatePkcs8KeyDer<'static>,
}
impl Prepared {
    /// Allocate only a transient IPv4 port. Binding sends no traffic.
    pub fn bind(scope: Scope) -> Result<Self> {
        let bind_ip = match scope {
            Scope::PublicV4 => Ipv4Addr::UNSPECIFIED,
            Scope::LoopbackV4 => Ipv4Addr::LOCALHOST,
        };
        let socket = UdpSocket::bind((bind_ip, 0)).context("无法分配临时 UDP 端口")?;
        let mut params = rcgen::CertificateParams::new(vec![NAME.to_owned()])?;
        let now = time::OffsetDateTime::now_utc();
        // Only used for one attempt. The validity window tolerates clock skew.
        params.not_before = now - time::Duration::hours(12);
        params.not_after = now + time::Duration::hours(12);
        let key = rcgen::KeyPair::generate()?;
        let cert = params.self_signed(&key)?.der().clone();
        let key = PrivatePkcs8KeyDer::from(key.serialize_der());
        Ok(Self {
            scope,
            socket,
            cert,
            key,
        })
    }
    fn offer(&self, candidate: SocketAddrV4) -> Offer {
        Offer {
            candidate,
            certificate: STANDARD_NO_PAD.encode(&self.cert),
        }
    }
    /// STUN must be selected locally, never by the peer. Uses the QUIC socket.
    pub fn public_offer(&self, stun: SocketAddrV4, cancel: &AtomicBool) -> Result<Offer> {
        ensure!(
            matches!(self.scope, Scope::PublicV4),
            "仅可为公开 IPv4 路径发现 STUN 地址"
        );
        Ok(self.offer(udp::observe(&self.socket, stun, self.scope, cancel)?))
    }
    pub fn loopback_offer(&self) -> Result<Offer> {
        ensure!(
            matches!(self.scope, Scope::LoopbackV4),
            "此操作仅适用于回环测试"
        );
        let SocketAddr::V4(addr) = self.socket.local_addr()? else {
            bail!("缺少 IPv4 UDP 候选");
        };
        Ok(self.offer(addr))
    }
    /// Run one bounded consented attempt. The fresh key is specific to this
    /// peer and attempt; successful negotiation is not a migration commit.
    pub fn open(
        self,
        role: Role,
        peer: Offer,
        key: &[u8; 32],
        cancel: &AtomicBool,
    ) -> Result<Path> {
        let Self {
            scope,
            socket,
            cert,
            key: local_key,
        } = self;
        ensure!(!cancel.load(Ordering::Acquire), "已取消 UDP 路径检查");
        ensure!(
            (128..=2048).contains(&peer.certificate.len()),
            "无效的 UDP 对端证书"
        );
        let peer_der = STANDARD_NO_PAD
            .decode(peer.certificate.as_bytes())
            .context("无效的 UDP 对端证书")?;
        ensure!(
            peer_der.as_slice() != cert.as_ref(),
            "UDP 对端证书不能与本机相同"
        );
        let mut roots = RootCertStore::empty();
        roots
            .add(CertificateDer::from(peer_der))
            .context("无效的 UDP 对端证书")?;
        let (client, server) = configs(role, roots, cert, local_key)?;
        udp::punch(&socket, peer.candidate, role, key, scope, cancel)?;
        socket.set_read_timeout(None)?;
        socket.set_write_timeout(None)?;
        socket.set_nonblocking(true)?;
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_io()
            .enable_time()
            .build()?;
        let (endpoint, conn, send, recv) = runtime.block_on(async {
            let mut endpoint = Endpoint::new(
                EndpointConfig::default(),
                server,
                socket,
                Arc::new(quinn::TokioRuntime),
            )?;
            if let Some(client) = client {
                endpoint.set_default_client_config(client);
            }
            let setup = handshake(&endpoint, role, SocketAddr::V4(peer.candidate));
            let (conn, send, recv) = tokio::select! {
                attempt = tokio::time::timeout(QUIC_DEADLINE, setup) => {
                    attempt.context("QUIC 协商超时")??
                },
                _ = cancelled(cancel) => bail!("已取消 UDP 路径检查"),
            };
            // No listener for new connections while an established session
            // is using this endpoint. The already-open stream is unaffected.
            endpoint.set_server_config(None);
            ensure!(!cancel.load(Ordering::Acquire), "已取消 UDP 路径检查");
            Ok::<_, anyhow::Error>((endpoint, conn, send, recv))
        })?;
        Ok(Path {
            owner: Arc::new(Owner {
                conn,
                _endpoint: endpoint,
                runtime,
            }),
            send,
            recv,
        })
    }
}

fn configs(
    role: Role,
    roots: RootCertStore,
    cert: CertificateDer<'static>,
    local_key: PrivatePkcs8KeyDer<'static>,
) -> Result<(Option<ClientConfig>, Option<ServerConfig>)> {
    // Use the same supported backend as Quinn's rustls-ring on Windows and
    // all three Android ABIs. Do not install or mutate the process default.
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut transport = TransportConfig::default();
    transport
        .max_concurrent_bidi_streams(1u8.into())
        .max_concurrent_uni_streams(0u8.into())
        .keep_alive_interval(Some(Duration::from_secs(2)))
        .datagram_receive_buffer_size(None)
        .datagram_send_buffer_size(0);
    let transport = Arc::new(transport);
    Ok(match role {
        Role::Initiator => {
            let mut tls = rustls::ClientConfig::builder_with_provider(provider)
                .with_protocol_versions(&[&rustls::version::TLS13])?
                .with_root_certificates(roots)
                .with_client_auth_cert(vec![cert], local_key.into())?;
            tls.alpn_protocols = vec![ALPN.to_vec()];
            tls.resumption = rustls::client::Resumption::disabled();
            let mut config = ClientConfig::new(Arc::new(QuicClientConfig::try_from(tls)?));
            config.transport_config(transport);
            (Some(config), None)
        }
        Role::Responder => {
            let check_peer =
                WebPkiClientVerifier::builder_with_provider(Arc::new(roots), provider.clone())
                    .build()?;
            let mut tls = rustls::ServerConfig::builder_with_provider(provider)
                .with_protocol_versions(&[&rustls::version::TLS13])?
                .with_client_cert_verifier(check_peer)
                .with_single_cert(vec![cert], local_key.into())?;
            tls.alpn_protocols = vec![ALPN.to_vec()];
            tls.send_tls13_tickets = 0;
            let mut config = ServerConfig::with_crypto(Arc::new(QuicServerConfig::try_from(tls)?));
            config.transport_config(transport);
            config.migration(false);
            (None, Some(config))
        }
    })
}

async fn cancelled(cancel: &AtomicBool) {
    while !cancel.load(Ordering::Acquire) {
        tokio::time::sleep(Duration::from_millis(40)).await;
    }
}

async fn handshake(
    endpoint: &Endpoint,
    role: Role,
    peer: SocketAddr,
) -> Result<(Connection, SendStream, RecvStream)> {
    let conn = match role {
        Role::Initiator => endpoint
            .connect(peer, NAME)?
            .await
            .context("QUIC 对端身份验证失败")?,
        Role::Responder => loop {
            let incoming = endpoint.accept().await.context("QUIC 端点已关闭")?;
            if incoming.remote_address() != peer {
                // Dropping Incoming would send a reply. Ignore sends nothing.
                incoming.ignore();
                continue;
            }
            break incoming.accept()?.await.context("QUIC 对端身份验证失败")?;
        },
    };
    let (mut send, mut recv);
    match role {
        Role::Initiator => {
            (send, recv) = conn.open_bi().await?;
            send.write_all(START).await?;
            let mut reply = [0u8; READY.len()];
            recv.read_exact(&mut reply).await?;
            ensure!(reply == READY, "UDP 对端没有确认传输");
        }
        Role::Responder => {
            (send, recv) = conn.accept_bi().await?;
            let mut request = [0u8; START.len()];
            recv.read_exact(&mut request).await?;
            ensure!(request == START, "无效的 UDP 传输确认");
            send.write_all(READY).await?;
        }
    }
    Ok((conn, send, recv))
}

struct Owner {
    conn: Connection,
    _endpoint: Endpoint,
    runtime: tokio::runtime::Runtime,
}

/// One verified reliable stream; not permission to initiate a desktop session.
pub struct Path {
    owner: Arc<Owner>,
    send: SendStream,
    recv: RecvStream,
}
impl Path {
    /// Use from blocking worker threads, outside an async Tokio runtime.
    pub fn split(self) -> (Reader, Writer, Close) {
        (
            Reader(self.owner.clone(), self.recv),
            Writer(self.owner.clone(), self.send),
            Close(self.owner),
        )
    }
}
pub struct Reader(Arc<Owner>, RecvStream);
impl Read for Reader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        self.0.runtime.block_on(async {
            tokio::time::timeout(IO_DEADLINE, self.1.read(buf))
                .await
                .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))?
                .map(|n| n.unwrap_or(0))
                .map_err(io::Error::other)
        })
    }
}
pub struct Writer(Arc<Owner>, SendStream);
impl Write for Writer {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        self.0.runtime.block_on(async {
            tokio::time::timeout(IO_DEADLINE, self.1.write(buf))
                .await
                .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))?
                .map_err(io::Error::other)
        })
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[derive(Clone)]
pub struct Close(Arc<Owner>);
impl Close {
    pub fn close(&self) {
        self.0.conn.close(0u8.into(), b"session closed");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    fn paired() -> (Prepared, Offer, Prepared, Offer) {
        let a = Prepared::bind(Scope::LoopbackV4).unwrap();
        let b = Prepared::bind(Scope::LoopbackV4).unwrap();
        let ao = a.loopback_offer().unwrap();
        let bo = b.loopback_offer().unwrap();
        (a, ao, b, bo)
    }
    #[test]
    fn transfers_real_reliable_data_and_closes() {
        let (a, ao, b, bo) = paired();
        let responder = thread::spawn(move || {
            b.open(Role::Responder, ao, &[5; 32], &AtomicBool::new(false))
                .unwrap()
        });
        let (mut ar, mut aw, a_close) = a
            .open(Role::Initiator, bo, &[5; 32], &AtomicBool::new(false))
            .unwrap()
            .split();
        let (mut br, mut bw, b_close) = responder.join().unwrap().split();
        let data: Vec<u8> = (0..105_013).map(|i| (i % 251) as u8).collect();
        aw.write_all(&data).unwrap();
        let mut received = vec![0; data.len()];
        br.read_exact(&mut received).unwrap();
        assert_eq!(received, data);
        bw.write_all(b"ok").unwrap();
        let mut ack = [0; 2];
        ar.read_exact(&mut ack).unwrap();
        assert_eq!(&ack, b"ok");
        b_close.close();
        assert!(matches!(ar.read(&mut ack), Err(_) | Ok(0)));
        a_close.close();
    }

    #[test]
    fn delayed_responder_and_idle_worker_owner_do_not_stall_negotiation() {
        let (a, ao, b, bo) = paired();
        let (release, hold) = std::sync::mpsc::channel();
        let responder = thread::spawn(move || {
            thread::sleep(Duration::from_millis(240));
            let path = b.open(Role::Responder, ao, &[4; 32], &AtomicBool::new(false))?;
            // A side may finish first. The UDP event loop must remain live
            // even while that side is blocked waiting for the TCP commit.
            hold.recv_timeout(Duration::from_secs(6))?;
            Ok::<Path, anyhow::Error>(path)
        });
        let path = a
            .open(Role::Initiator, bo, &[4; 32], &AtomicBool::new(false))
            .unwrap();
        release.send(()).unwrap();
        let (_ar, mut aw, _a_close) = path.split();
        let (mut br, _bw, _b_close) = responder.join().unwrap().unwrap().split();
        aw.write_all(b"upgraded").unwrap();
        let mut received = [0; 8];
        br.read_exact(&mut received).unwrap();
        assert_eq!(&received, b"upgraded");
    }
    #[test]
    fn cert_pinning_rejects_wrong_identity_on_either_side() {
        for target in [Role::Initiator, Role::Responder] {
            let (a, mut ao, b, mut bo) = paired();
            let extra = Prepared::bind(Scope::LoopbackV4)
                .unwrap()
                .loopback_offer()
                .unwrap();
            if target == Role::Initiator {
                bo.certificate = extra.certificate;
            } else {
                ao.certificate = extra.certificate;
            }
            let responder = thread::spawn(move || {
                b.open(Role::Responder, ao, &[9; 32], &AtomicBool::new(false))
            });
            let dial = a.open(Role::Initiator, bo, &[9; 32], &AtomicBool::new(false));
            assert!(dial.is_err());
            assert!(responder.join().unwrap().is_err());
        }
    }
}
