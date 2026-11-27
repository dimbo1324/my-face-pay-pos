use crate::MetricsRegistry;
use crate::metrics::Gauge;
use rustls::SignatureScheme;
use rustls::client::ResolvesClientCert;
use rustls::crypto::ring::sign::any_supported_type;
use rustls::pki_types::CertificateDer;
use rustls::pki_types::PrivateKeyDer;
use rustls::pki_types::pem::PemObject as _;
use rustls::server::ClientHello;
use rustls::server::ResolvesServerCert;
use rustls::sign::CertifiedKey;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::RwLock;
use std::time::Duration;
use time::OffsetDateTime;
use x509_parser::prelude::FromDer as _;
use x509_parser::prelude::X509Certificate;
use zeroize::Zeroizing;

/// Errors when loading or hot-reloading a SPIFFE/SPIRE or PKI X.509 identity.
#[derive(Debug, thiserror::Error)]
pub enum SvidReloadError {
    #[error("cannot read {path}: {source}")]
    Read {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("invalid PEM certificate chain in {path}: {reason}")]
    InvalidCert { path: String, reason: String },
    #[error("invalid PEM private key in {path}: {reason}")]
    InvalidKey { path: String, reason: String },
    #[error("unsupported or mismatched private key: {0}")]
    SigningKey(String),
    #[error("certificate in {path} is outside its validity period")]
    OutsideValidity { path: String },
    #[error("the active identity lock is poisoned")]
    Poisoned,
}

/// Prometheus gauge exposing seconds remaining until the active TLS leaf certificate expires
/// (`facepay_tls_cert_expiry_seconds`). Negative values indicate an already-expired cert.
#[derive(Debug, Clone)]
pub struct TlsExpiryMetrics {
    expiry_seconds: Gauge,
}

impl TlsExpiryMetrics {
    pub fn register(registry: &MetricsRegistry) -> Self {
        let expiry_seconds = registry.gauge(
            "facepay_tls_cert_expiry_seconds",
            "Seconds remaining until the active mTLS leaf certificate expires",
        );

        Self { expiry_seconds }
    }

    pub fn detached() -> Self {
        Self {
            expiry_seconds: Gauge::default(),
        }
    }

    pub fn set_seconds_remaining(
        &self,
        seconds: i64,
    ) {
        self.expiry_seconds.set(seconds);
    }

    pub fn seconds_remaining(&self) -> i64 {
        self.expiry_seconds.get()
    }
}

/// Hot-reloadable TLS server/client identity backed by PEM files (such as SPIFFE/SPIRE
/// X.509-SVID bundles written by `spire-agent` or `OpenBao` Agent).
///
/// Implements both [`ResolvesServerCert`] and [`ResolvesClientCert`]. On reload failure
/// (partial write, corrupt PEM, missing file), the previously valid [`CertifiedKey`] stays
/// active and the error is returned so callers can log and alert (fail-closed).
pub struct ReloadableTlsIdentity {
    cert_path: PathBuf,
    key_path: PathBuf,
    active: RwLock<Arc<CertifiedKey>>,
    metrics: TlsExpiryMetrics,
}

impl std::fmt::Debug for ReloadableTlsIdentity {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter
            .debug_struct("ReloadableTlsIdentity")
            .field("cert_path", &self.cert_path)
            .field("key_path", &self.key_path)
            .field("expiry_seconds", &self.metrics.seconds_remaining())
            .finish_non_exhaustive()
    }
}

impl ReloadableTlsIdentity {
    /// Loads the initial certificate chain and private key from disk.
    pub fn load(
        cert_path: impl Into<PathBuf>,
        key_path: impl Into<PathBuf>,
        metrics: TlsExpiryMetrics,
    ) -> Result<Self, SvidReloadError> {
        let cert_path = cert_path.into();
        let key_path = key_path.into();
        let (certified_key, expiry_unix) = Self::read_pair(&cert_path, &key_path)?;

        Self::update_metric(&metrics, expiry_unix);

        Ok(Self {
            cert_path,
            key_path,
            active: RwLock::new(Arc::new(certified_key)),
            metrics,
        })
    }

    /// Re-reads the certificate and private key from disk and atomically swaps them in.
    /// If reading or parsing fails, the previous valid identity remains untouched.
    pub fn reload(&self) -> Result<i64, SvidReloadError> {
        let (certified_key, expiry_unix) = Self::read_pair(&self.cert_path, &self.key_path)?;
        let mut guard = self.active.write().map_err(|_| SvidReloadError::Poisoned)?;

        *guard = Arc::new(certified_key);
        drop(guard);

        let remaining = Self::update_metric(&self.metrics, expiry_unix);

        tracing::info!(
            cert_path = %self.cert_path.display(),
            seconds_remaining = remaining,
            "reloaded mTLS SVID certificate"
        );

        Ok(remaining)
    }

    /// Spawns a background Tokio task that periodically reloads the PEM pair until `shutdown`.
    pub fn spawn_watcher(
        self: &Arc<Self>,
        interval: Duration,
        shutdown: crate::ShutdownSignal,
    ) -> tokio::task::JoinHandle<()> {
        let identity = Arc::clone(self);

        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(interval);

            ticker.tick().await;

            loop {
                tokio::select! {
                    () = shutdown.clone().wait() => break,
                    _ = ticker.tick() => {
                        if let Err(error) = identity.reload() {
                            tracing::warn!(
                                %error,
                                cert_path = %identity.cert_path.display(),
                                "mTLS SVID reload failed; keeping previous active certificate"
                            );
                        }
                    }
                }
            }
        })
    }

    pub fn current(&self) -> Arc<CertifiedKey> {
        self.active.read().map_or_else(
            |poisoned| Arc::clone(&poisoned.into_inner()),
            |guard| Arc::clone(&guard),
        )
    }

    fn update_metric(
        metrics: &TlsExpiryMetrics,
        expiry_unix: i64,
    ) -> i64 {
        let now = OffsetDateTime::now_utc().unix_timestamp();
        let remaining = expiry_unix.saturating_sub(now);

        metrics.set_seconds_remaining(remaining);

        remaining
    }

    fn read_pair(
        cert_path: &Path,
        key_path: &Path,
    ) -> Result<(CertifiedKey, i64), SvidReloadError> {
        let cert_bytes = std::fs::read(cert_path).map_err(|source| SvidReloadError::Read {
            path: cert_path.display().to_string(),
            source,
        })?;
        let key_bytes =
            Zeroizing::new(
                std::fs::read(key_path).map_err(|source| SvidReloadError::Read {
                    path: key_path.display().to_string(),
                    source,
                })?,
            );

        let certs = CertificateDer::pem_slice_iter(&cert_bytes)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| SvidReloadError::InvalidCert {
                path: cert_path.display().to_string(),
                reason: error.to_string(),
            })?;

        let leaf = certs.first().ok_or_else(|| SvidReloadError::InvalidCert {
            path: cert_path.display().to_string(),
            reason: "no certificates found".to_owned(),
        })?;

        let (_, parsed_leaf) = X509Certificate::from_der(leaf.as_ref()).map_err(|error| {
            SvidReloadError::InvalidCert {
                path: cert_path.display().to_string(),
                reason: format!("DER parse error: {error}"),
            }
        })?;
        let expiry_unix = parsed_leaf.validity().not_after.timestamp();

        if !parsed_leaf.validity().is_valid() {
            return Err(SvidReloadError::OutsideValidity {
                path: cert_path.display().to_string(),
            });
        }

        let key = PrivateKeyDer::from_pem_slice(&key_bytes).map_err(|error| {
            SvidReloadError::InvalidKey {
                path: key_path.display().to_string(),
                reason: error.to_string(),
            }
        })?;
        let signing_key = any_supported_type(&key)
            .map_err(|error| SvidReloadError::SigningKey(error.to_string()))?;

        let certified_key = CertifiedKey::new(certs, signing_key);

        certified_key
            .keys_match()
            .map_err(|error| SvidReloadError::SigningKey(error.to_string()))?;

        Ok((certified_key, expiry_unix))
    }
}

impl ResolvesServerCert for ReloadableTlsIdentity {
    fn resolve(
        &self,
        _client_hello: ClientHello<'_>,
    ) -> Option<Arc<CertifiedKey>> {
        Some(self.current())
    }
}

impl ResolvesClientCert for ReloadableTlsIdentity {
    fn resolve(
        &self,
        _root_hint_subjects: &[&[u8]],
        _sigschemes: &[SignatureScheme],
    ) -> Option<Arc<CertifiedKey>> {
        Some(self.current())
    }

    fn has_certs(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TestLogging;
    use rcgen::generate_simple_self_signed;
    use tempfile::TempDir;

    fn write_self_signed(
        dir: &Path,
        cn: &str,
    ) -> (PathBuf, PathBuf, Vec<u8>) {
        let cert = generate_simple_self_signed(vec![cn.to_owned()]).expect("generate cert");
        let cert_path = dir.join("svid.crt");
        let key_path = dir.join("svid.key");

        std::fs::write(&cert_path, cert.cert.pem()).expect("write cert");
        std::fs::write(&key_path, cert.signing_key.serialize_pem()).expect("write key");

        (cert_path, key_path, cert.cert.der().as_ref().to_vec())
    }

    #[test]
    fn loads_hot_reloads_and_preserves_previous_cert_on_corrupt_write() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let dir = TempDir::new().expect("tempdir");
        let (cert_path, key_path, first_der) = write_self_signed(dir.path(), "gateway.v1.local");
        let metrics = TlsExpiryMetrics::detached();
        let identity =
            ReloadableTlsIdentity::load(&cert_path, &key_path, metrics.clone()).expect("load");

        assert_eq!(identity.current().cert[0].as_ref(), first_der.as_slice());
        assert!(metrics.seconds_remaining() > 0);

        let (_, _, second_der) = write_self_signed(dir.path(), "gateway.v2.local");

        assert_ne!(first_der, second_der);
        identity.reload().expect("hot reload");
        assert_eq!(identity.current().cert[0].as_ref(), second_der.as_slice());

        std::fs::write(&cert_path, "NOT A PEM FILE").expect("corrupt cert");
        assert!(identity.reload().is_err());
        assert_eq!(identity.current().cert[0].as_ref(), second_der.as_slice());
    }

    #[test]
    fn a_certificate_paired_with_another_key_is_refused_and_the_old_identity_stays() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let dir = TempDir::new().expect("tempdir");
        let (cert_path, key_path, first_der) = write_self_signed(dir.path(), "gateway.v1.local");
        let identity =
            ReloadableTlsIdentity::load(&cert_path, &key_path, TlsExpiryMetrics::detached())
                .expect("load");
        let rotated = generate_simple_self_signed(vec!["gateway.v2.local".to_owned()])
            .expect("generate cert");

        std::fs::write(&cert_path, rotated.cert.pem()).expect("write only the certificate");

        assert!(matches!(
            identity.reload(),
            Err(SvidReloadError::SigningKey(_))
        ));
        assert_eq!(identity.current().cert[0].as_ref(), first_der.as_slice());
    }
}
