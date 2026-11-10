use crate::ClientCertFingerprint;
use crate::metrics::HandshakeFailure;
use crate::metrics::TlsMetrics;
use crate::tls::config::TlsEndpoint;
use crate::tls::config::TlsLimits;
use crate::tls::connection::TlsConnection;
use axum::extract::connect_info::Connected;
use axum::serve::IncomingStream;
use axum::serve::Listener;
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::net::TcpStream;
use tokio::sync::OwnedSemaphorePermit;
use tokio::sync::Semaphore;
use tokio::sync::TryAcquireError;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio::task::JoinSet;
use tokio_rustls::TlsAcceptor;

/// Finished connections waiting for the HTTP server to pick them up.
const HANDOFF_QUEUE: usize = 16;

/// Who is on the other end of an accepted connection: its address, and the fingerprint of
/// the client certificate the TLS handshake verified (absent when the listener does not ask
/// for one). This is the only source of a terminal's identity.
#[derive(Debug, Clone)]
pub struct TlsPeer {
    address: SocketAddr,
    certificate: Option<ClientCertFingerprint>,
}

impl TlsPeer {
    pub fn address(&self) -> SocketAddr {
        self.address
    }

    pub fn certificate(&self) -> Option<&ClientCertFingerprint> {
        self.certificate.as_ref()
    }
}

impl Connected<IncomingStream<'_, TlsListener>> for TlsPeer {
    fn connect_info(stream: IncomingStream<'_, TlsListener>) -> Self {
        stream.remote_addr().clone()
    }
}

/// Accepts TCP connections, runs the TLS handshakes on tasks of their own (so a slow or
/// silent client delays nobody) and hands only completed, verified connections to the HTTP
/// server. Connections and concurrent handshakes are bounded; a handshake has a deadline.
#[derive(Debug)]
pub struct TlsListener {
    local: SocketAddr,
    verified: mpsc::Receiver<(TlsConnection, TlsPeer)>,
    accepting: JoinHandle<()>,
}

impl TlsListener {
    #[tracing::instrument(skip_all, fields(address = %address))]
    pub async fn bind(
        address: &str,
        endpoint: TlsEndpoint,
    ) -> Result<Self, std::io::Error> {
        let tcp = TcpListener::bind(address).await?;
        let local = tcp.local_addr()?;
        let (sender, verified) = mpsc::channel(HANDOFF_QUEUE);
        let accepting = AcceptLoop {
            tcp,
            connections: Arc::new(Semaphore::new(endpoint.limits.max_connections)),
            metrics: endpoint.metrics.clone(),
            handshaker: Arc::new(Handshaker {
                metrics: endpoint.metrics,
                acceptor: TlsAcceptor::from(endpoint.server),
                limits: endpoint.limits,
                client_certificate_required: endpoint.client_certificate_required,
                handshakes: Semaphore::new(endpoint.limits.max_handshakes),
                failures: AtomicU64::new(0),
                verified: sender,
            }),
        };

        tracing::info!(
            max_connections = endpoint.limits.max_connections,
            client_certificate_required = endpoint.client_certificate_required,
            "TLS listener is bound"
        );

        Ok(Self {
            local,
            verified,
            accepting: tokio::spawn(accepting.run()),
        })
    }
}

impl Drop for TlsListener {
    fn drop(&mut self) {
        self.accepting.abort();
    }
}

impl Listener for TlsListener {
    type Io = TlsConnection;

    type Addr = TlsPeer;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        let Some(accepted) = self.verified.recv().await else {
            tracing::error!("the TLS accept loop stopped; no further connections are served");

            return std::future::pending().await;
        };

        accepted
    }

    fn local_addr(&self) -> std::io::Result<Self::Addr> {
        Ok(TlsPeer {
            address: self.local,
            certificate: None,
        })
    }
}

struct AcceptLoop {
    tcp: TcpListener,
    connections: Arc<Semaphore>,
    metrics: TlsMetrics,
    handshaker: Arc<Handshaker>,
}

impl AcceptLoop {
    /// A connection slot is taken before `accept`, so over the limit new clients wait in the
    /// kernel backlog instead of costing memory here.
    async fn run(self) {
        let mut running = JoinSet::new();

        loop {
            while running.try_join_next().is_some() {}

            let slot = match Arc::clone(&self.connections).try_acquire_owned() {
                Ok(slot) => slot,
                Err(TryAcquireError::NoPermits) => {
                    self.metrics.connection_cap_reached();

                    let Ok(slot) = Arc::clone(&self.connections).acquire_owned().await else {
                        return;
                    };

                    slot
                }
                Err(TryAcquireError::Closed) => return,
            };

            match self.tcp.accept().await {
                Ok((stream, remote)) => {
                    let handshaker = Arc::clone(&self.handshaker);

                    running.spawn(async move { handshaker.admit(stream, remote, slot).await });
                }
                Err(error) => {
                    tracing::warn!(%error, "accepting a TCP connection failed");

                    if !is_client_side(error.kind()) {
                        tokio::time::sleep(Duration::from_secs(1)).await;
                    }
                }
            }
        }
    }
}

fn is_client_side(kind: std::io::ErrorKind) -> bool {
    matches!(
        kind,
        std::io::ErrorKind::ConnectionAborted
            | std::io::ErrorKind::ConnectionRefused
            | std::io::ErrorKind::ConnectionReset
    )
}

struct Handshaker {
    acceptor: TlsAcceptor,
    limits: TlsLimits,
    client_certificate_required: bool,
    handshakes: Semaphore,
    failures: AtomicU64,
    verified: mpsc::Sender<(TlsConnection, TlsPeer)>,
    metrics: TlsMetrics,
}

impl Handshaker {
    /// Runs one handshake and, when it succeeds, hands the connection over. A failure is a
    /// debug event plus a counter; the counter is reported as a warning only at powers of
    /// two, so a port scan or a flood of misconfigured clients cannot flood the log.
    async fn admit(
        &self,
        stream: TcpStream,
        remote: SocketAddr,
        slot: OwnedSemaphorePermit,
    ) {
        if let Err(error) = stream.set_nodelay(true) {
            tracing::debug!(%error, "TCP_NODELAY could not be set");
        }

        let handshake = tokio::time::timeout(self.limits.handshake_timeout, async {
            let _running = self.handshakes.acquire().await.ok()?;

            Some(self.acceptor.accept(stream).await)
        })
        .await;
        let stream = match handshake {
            Ok(Some(Ok(stream))) => stream,
            Ok(Some(Err(error))) => {
                return self.failed(remote, HandshakeFailure::Error, &error.to_string());
            }
            Ok(None) => return,
            Err(_) => {
                return self.failed(remote, HandshakeFailure::Timeout, "the handshake timed out");
            }
        };
        let certificate = stream
            .get_ref()
            .1
            .peer_certificates()
            .and_then(<[_]>::first)
            .map(|der| ClientCertFingerprint::from_certificate_der(der.as_ref()));

        if self.client_certificate_required && certificate.is_none() {
            return self.failed(
                remote,
                HandshakeFailure::NoClientCertificate,
                "no client certificate after the handshake",
            );
        }

        let connection = TlsConnection::new(
            stream,
            self.limits.idle_timeout,
            self.limits.max_connection_age,
            slot,
            self.metrics.clone(),
        );
        let peer = TlsPeer {
            address: remote,
            certificate,
        };

        tracing::debug!(%remote, "TLS connection established");

        if self.verified.send((connection, peer)).await.is_err() {
            tracing::debug!(%remote, "the HTTP server is gone; connection dropped");
        }
    }

    fn failed(
        &self,
        remote: SocketAddr,
        failure: HandshakeFailure,
        reason: &str,
    ) {
        self.metrics.handshake_failed(failure);

        let total = self.failures.fetch_add(1, Ordering::Relaxed) + 1;

        tracing::debug!(%remote, reason, "TLS handshake failed");

        if total.is_power_of_two() {
            tracing::warn!(
                failed_handshakes = total,
                last_reason = reason,
                "TLS handshakes are failing (count since start, reported at powers of two)"
            );
        }
    }
}
