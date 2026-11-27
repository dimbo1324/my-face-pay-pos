//! Shared runtime for every FacePay backend service.
//!
//! A service binary does nothing but describe itself and hand control to
//! [`ServiceRuntime`]; configuration, structured logging into `out/logs`, health
//! endpoints and graceful shutdown are identical across services by construction.

mod attestation;
mod config;
mod error;
mod fingerprint;
mod health;
mod log_level;
pub mod loopback;
pub mod metrics;
mod openbao;
mod resources;
mod runtime;
mod secret;
mod shutdown;
mod svid_reloader;
mod symmetric_key;
mod telemetry;
pub mod testing;
mod tls;

pub use attestation::ANDROID_KEY_ATTESTATION_OID;
pub use attestation::AndroidKeyAttestationVerifier;
pub use attestation::AttestationError;
pub use attestation::AttestationPolicy;
pub use attestation::AttestationSecurityLevel;
pub use attestation::VerifiedAttestation;
pub use attestation::VerifiedBootState;
pub use config::DEFAULT_LOG_FILTER;
pub use config::HealthConfig;
pub use config::LogConfig;
pub use config::LogFormat;
pub use config::PlatformConfig;
pub use config::load_service_config;
pub use error::PlatformError;
pub use fingerprint::CERT_FINGERPRINT_HEX_LEN;
pub use fingerprint::CertFingerprint;
pub use fingerprint::FingerprintError;
pub use fingerprint::hex_decode_lower;
pub use fingerprint::hex_lower;
pub use health::HealthServer;
pub use log_level::LOG_LEVEL_FILE_NAME;
pub use log_level::LogLevel;
pub use log_level::ResolvedLevel;
pub use metrics::MetricsRegistry;
pub use openbao::DynamicDbCredentials;
pub use openbao::OpenBaoClient;
pub use openbao::OpenBaoConfig;
pub use openbao::OpenBaoError;
pub use openbao::PkiIssuedCert;
pub use resources::BudgetSource;
pub use resources::MachineBudget;
pub use runtime::ServiceDescriptor;
pub use runtime::ServiceRuntime;
pub use secret::Secret;
pub use shutdown::ShutdownSignal;
pub use shutdown::ShutdownTrigger;
pub use svid_reloader::ReloadableTlsIdentity;
pub use svid_reloader::SvidReloadError;
pub use svid_reloader::TlsExpiryMetrics;
pub use symmetric_key::MIN_SYMMETRIC_KEY_BYTES;
pub use symmetric_key::SymmetricKey;
pub use symmetric_key::SymmetricKeyError;
pub use telemetry::LogReloadHandle;
pub use telemetry::Telemetry;
pub use tls::TlsClientConfig;
pub use tls::TlsConfigError;
