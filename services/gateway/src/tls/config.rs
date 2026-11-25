use crate::metrics::TlsMetrics;
use crate::shared::ALPN_HTTP_1_1;
use rustls::RootCertStore;
use rustls::ServerConfig;
use rustls::pki_types::CertificateDer;
use rustls::pki_types::PrivateKeyDer;
use rustls::pki_types::pem::PemObject;
use rustls::server::NoServerSessionStorage;
use rustls::server::WebPkiClientVerifier;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

#[derive(Debug, thiserror::Error)]
pub enum TlsError {
    #[error("TLS file {path} cannot be read: {source}")]
    Read {
        path: String,
        source: std::io::Error,
    },
    #[error("TLS file {path} holds no certificate in PEM format")]
    NoCertificate { path: String },
    #[error("TLS file {path} holds no usable private key in PEM format")]
    NoPrivateKey { path: String },
    #[error("TLS file {path} holds an invalid certificate: {reason}")]
    InvalidCertificate { path: String, reason: String },
    #[error("TLS setting {0} is out of range")]
    Setting(&'static str),
    #[error("the server certificate and key are unusable: {0}")]
    Server(rustls::Error),
    #[error("the client CA cannot verify certificates: {0}")]
    ClientVerifier(String),
}

/// Where a listener finds its certificates (`tls` block of the terminal listener,
/// `bank.tls` block of the bank listener). Only paths are configuration; the private key is
/// read from its file at startup and is never logged.
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TlsConfig {
    /// PEM file: the server certificate, then any intermediates.
    pub cert_file: PathBuf,
    /// PEM file: the private key of `cert_file` (PKCS#8, PKCS#1 or SEC1).
    pub key_file: PathBuf,
    /// PEM file with the CA certificates that sign accepted client certificates. When set,
    /// a client without a valid certificate is refused in the handshake. The terminal
    /// listener requires it; the bank listener may leave it out (the API key authenticates).
    #[serde(default)]
    pub client_ca_file: Option<PathBuf>,
    /// Connections held open at the same time; further ones wait in the kernel backlog.
    #[serde(default = "TlsConfig::default_max_connections")]
    pub max_connections: usize,
    /// Handshakes running at the same time.
    #[serde(default = "TlsConfig::default_max_handshakes")]
    pub max_handshakes: usize,
    /// Time allowed from the TCP accept to a finished handshake.
    #[serde(default = "TlsConfig::default_handshake_timeout_seconds")]
    pub handshake_timeout_seconds: u64,
    /// A connection that moves no data for this long is closed.
    #[serde(default = "TlsConfig::default_idle_timeout_seconds")]
    pub idle_timeout_seconds: u64,
    /// Hard upper bound on the age of a connection, however active it is. A client that
    /// trickles bytes (slow headers or slow body) keeps the idle clock running forever; this
    /// bound closes it anyway. `axum::serve` has no header-read timeout, so this is the bound
    /// for slow headers. Terminals simply reconnect. Must exceed `idle_timeout_seconds`.
    #[serde(default = "TlsConfig::default_max_connection_seconds")]
    pub max_connection_seconds: u64,
}

/// Connection bounds and timeouts of a TLS listener.
#[derive(Debug, Clone, Copy)]
pub struct TlsLimits {
    pub(crate) max_connections: usize,
    pub(crate) max_handshakes: usize,
    pub(crate) handshake_timeout: Duration,
    pub(crate) idle_timeout: Duration,
    pub(crate) max_connection_age: Duration,
}

/// A TLS listener's loaded and checked configuration: everything needed to accept
/// connections, with no file left to read.
#[derive(Clone)]
pub struct TlsEndpoint {
    pub(crate) server: Arc<ServerConfig>,
    pub(crate) limits: TlsLimits,
    pub(crate) client_certificate_required: bool,
    pub(crate) metrics: TlsMetrics,
}

impl std::fmt::Debug for TlsEndpoint {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter
            .debug_struct("TlsEndpoint")
            .field("limits", &self.limits)
            .field(
                "client_certificate_required",
                &self.client_certificate_required,
            )
            .finish_non_exhaustive()
    }
}

impl TlsEndpoint {
    /// Reports handshake failures, connection-cap waits and closes of this listener.
    #[must_use]
    pub(crate) fn with_metrics(
        mut self,
        metrics: TlsMetrics,
    ) -> Self {
        self.metrics = metrics;
        self
    }
}

impl TlsConfig {
    const fn default_max_connections() -> usize {
        1024
    }

    const fn default_max_handshakes() -> usize {
        64
    }

    const fn default_handshake_timeout_seconds() -> u64 {
        10
    }

    const fn default_idle_timeout_seconds() -> u64 {
        60
    }

    const fn default_max_connection_seconds() -> u64 {
        600
    }

    /// Reads the certificate files and builds the acceptor settings: TLS 1.3 only, no session
    /// resumption (every connection is verified afresh), HTTP/1.1 only. Blocking file reads
    /// are fine here: this runs once at startup, before anything is served.
    #[tracing::instrument(skip_all, fields(client_certificates = self.client_ca_file.is_some()))]
    pub fn endpoint(&self) -> Result<TlsEndpoint, TlsError> {
        let limits = self.limits()?;
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let builder = ServerConfig::builder_with_provider(Arc::clone(&provider))
            .with_protocol_versions(&[&rustls::version::TLS13])
            .map_err(TlsError::Server)?;
        let builder = match &self.client_ca_file {
            Some(path) => {
                let verifier =
                    WebPkiClientVerifier::builder_with_provider(Self::roots(path)?, provider)
                        .build()
                        .map_err(|error| TlsError::ClientVerifier(error.to_string()))?;

                builder.with_client_cert_verifier(verifier)
            }
            None => builder.with_no_client_auth(),
        };
        let mut server = builder
            .with_single_cert(
                Self::certificates(&self.cert_file)?,
                Self::private_key(&self.key_file)?,
            )
            .map_err(TlsError::Server)?;

        server.alpn_protocols = vec![ALPN_HTTP_1_1.to_vec()];
        server.session_storage = Arc::new(NoServerSessionStorage {});
        server.send_tls13_tickets = 0;

        Ok(TlsEndpoint {
            server: Arc::new(server),
            limits,
            client_certificate_required: self.client_ca_file.is_some(),
            metrics: TlsMetrics::detached("unlabelled"),
        })
    }

    fn limits(&self) -> Result<TlsLimits, TlsError> {
        if self.max_connections == 0 {
            return Err(TlsError::Setting("max_connections"));
        }

        if self.max_handshakes == 0 {
            return Err(TlsError::Setting("max_handshakes"));
        }

        if self.handshake_timeout_seconds == 0 {
            return Err(TlsError::Setting("handshake_timeout_seconds"));
        }

        if self.idle_timeout_seconds == 0 {
            return Err(TlsError::Setting("idle_timeout_seconds"));
        }

        if self.max_connection_seconds <= self.idle_timeout_seconds {
            return Err(TlsError::Setting("max_connection_seconds"));
        }

        Ok(TlsLimits {
            max_connections: self.max_connections,
            max_handshakes: self.max_handshakes,
            handshake_timeout: Duration::from_secs(self.handshake_timeout_seconds),
            idle_timeout: Duration::from_secs(self.idle_timeout_seconds),
            max_connection_age: Duration::from_secs(self.max_connection_seconds),
        })
    }

    fn read(path: &Path) -> Result<Vec<u8>, TlsError> {
        std::fs::read(path).map_err(|source| TlsError::Read {
            path: path.display().to_string(),
            source,
        })
    }

    pub(crate) fn certificates(path: &Path) -> Result<Vec<CertificateDer<'static>>, TlsError> {
        let bytes = Self::read(path)?;
        let certificates = CertificateDer::pem_slice_iter(&bytes)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| TlsError::InvalidCertificate {
                path: path.display().to_string(),
                reason: error.to_string(),
            })?;

        if certificates.is_empty() {
            return Err(TlsError::NoCertificate {
                path: path.display().to_string(),
            });
        }

        Ok(certificates)
    }

    fn private_key(path: &Path) -> Result<PrivateKeyDer<'static>, TlsError> {
        let bytes = Self::read(path)?;

        PrivateKeyDer::from_pem_slice(&bytes).map_err(|_| TlsError::NoPrivateKey {
            path: path.display().to_string(),
        })
    }

    fn roots(path: &Path) -> Result<Arc<RootCertStore>, TlsError> {
        let mut roots = RootCertStore::empty();

        for certificate in Self::certificates(path)? {
            roots
                .add(certificate)
                .map_err(|error| TlsError::InvalidCertificate {
                    path: path.display().to_string(),
                    reason: error.to_string(),
                })?;
        }

        Ok(Arc::new(roots))
    }
}
