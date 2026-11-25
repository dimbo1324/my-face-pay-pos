//! The bank channel (`/bank/v1`): a partner bank enrols and revokes its own customers from a
//! photo. It is a separate route group with its own authentication (a partner API key) and
//! its own listener; nothing of the terminal API is reachable through it.

mod auth;
mod channel;
#[cfg(feature = "demo")]
mod demo;
mod enrollment;
mod error;
mod json;
mod limited;
mod listen;
mod router;
mod service;

use crate::tls::TlsConfig;
use crate::tls::TlsError;
pub use auth::ApiKeyAuth;
pub use auth::ApiKeyError;
pub use auth::FailureThrottle;
pub use channel::BankChannel;
pub use channel::BankWiring;
pub use error::BankError;
pub use error::BankErrorKind;
use facepay_platform::Secret;
pub use listen::ListenAddress;
pub use listen::ListenError;
pub use router::bank_router;
pub use service::BankAccess;
pub use service::BankService;
pub use service::BankSettings;
pub use service::BankStores;

/// The bank channel's settings (`FACEPAY_GATEWAY__BANK__*`). Without them the channel is off.
#[derive(Debug, serde::Deserialize)]
pub struct BankConfig {
    /// Where the bank channel listens: a listener of its own, never the terminal one. Without
    /// a `tls` block it serves plain HTTP, so it must be a loopback address unless
    /// `allow_plaintext_http` is set.
    pub bind_address: String,
    /// Server TLS for the listener (`FACEPAY_GATEWAY__BANK__TLS__*`). The API key still
    /// authenticates the partner; `client_ca_file` additionally demands a client certificate.
    #[serde(default)]
    pub tls: Option<TlsConfig>,
    /// The tenant all bank customers belong to; it must exist in the database.
    pub tenant_id: uuid::Uuid,
    /// The partner API key: 256 random bits, as 43 base64url or 64 hex characters.
    pub api_key: Secret,
    /// Refuse enrollments and erasures that carry no `X-Operator-Id` header
    /// (`FACEPAY_GATEWAY__BANK__REQUIRE_OPERATOR_ID`). Off by default: bank-v1 documents the
    /// header as optional, so turning it on is a per-deployment agreement with the bank.
    #[serde(default)]
    pub require_operator_id: bool,
    /// Valid requests per minute, and wrong-key attempts per minute before a lockout.
    pub rate_limit_per_minute: u32,
    /// Largest accepted photo before base64, in bytes. It must not exceed the worker's own
    /// limit nor half of the NATS `max_payload`.
    pub max_photo_bytes: usize,
    /// The worker's `MAX_PHOTO_BYTES`; the gateway refuses to start with a larger photo limit.
    pub worker_max_photo_bytes: usize,
    /// Requests handled at the same time; more are refused with `rate_limited`.
    pub max_concurrent_requests: usize,
    /// Explicit permission to serve plain HTTP on a non-loopback address, for deployments
    /// where TLS is terminated in front of the gateway. Not needed (and ignored) when `tls`
    /// is set.
    #[serde(default)]
    pub allow_plaintext_http: bool,
    /// Total time one request may take, body read and handler together, in seconds
    /// (`FACEPAY_GATEWAY__BANK__REQUEST_TIMEOUT_SECONDS`, 5 to 600); a slower one is answered
    /// with 408.
    #[serde(default = "default_request_timeout_seconds")]
    pub request_timeout_seconds: u64,
}

pub(crate) const fn default_request_timeout_seconds() -> u64 {
    60
}

/// The allowed range of a request timeout, in seconds, for both listeners.
pub(crate) const REQUEST_TIMEOUT_RANGE_SECONDS: std::ops::RangeInclusive<u64> = 5..=600;

#[derive(Debug, thiserror::Error)]
pub enum BankConfigError {
    #[error(transparent)]
    ApiKey(#[from] ApiKeyError),
    #[error(transparent)]
    Listener(#[from] ListenError),
    #[error(transparent)]
    Tls(#[from] TlsError),
    #[error("bank setting {0} is out of range")]
    Setting(&'static str),
    #[error(
        "max_photo_bytes {photo} exceeds the limit of {ceiling} bytes (the smaller of the worker's limit and half of the NATS max_payload)"
    )]
    PhotoLimit { photo: usize, ceiling: usize },
}

impl BankConfig {
    /// Checks everything that needs no network: the key, the listener (and its certificate
    /// files when TLS is configured), the numeric limits. Call it before any connection is
    /// opened.
    pub fn validate(&self) -> Result<(), BankConfigError> {
        ApiKeyAuth::new(&self.api_key)?;

        match &self.tls {
            Some(tls) => {
                tls.endpoint()?;
            }
            None => ListenAddress::check(
                "bank channel",
                &self.bind_address,
                self.allow_plaintext_http,
            )?,
        }

        if self.rate_limit_per_minute == 0 {
            return Err(BankConfigError::Setting("rate_limit_per_minute"));
        }

        if self.max_concurrent_requests == 0 {
            return Err(BankConfigError::Setting("max_concurrent_requests"));
        }

        if !REQUEST_TIMEOUT_RANGE_SECONDS.contains(&self.request_timeout_seconds) {
            return Err(BankConfigError::Setting("request_timeout_seconds"));
        }

        if self.max_photo_bytes == 0 {
            return Err(BankConfigError::Setting("max_photo_bytes"));
        }

        if self.max_photo_bytes > self.worker_max_photo_bytes {
            return Err(BankConfigError::PhotoLimit {
                photo: self.max_photo_bytes,
                ceiling: self.worker_max_photo_bytes,
            });
        }

        Ok(())
    }

    /// Checks the photo limit against the NATS server's `max_payload`, known once connected.
    pub fn check_nats_payload(
        &self,
        max_payload: usize,
    ) -> Result<(), BankConfigError> {
        let ceiling = max_payload
            .checked_div(2)
            .ok_or(BankConfigError::Setting("max_payload"))?
            .min(self.worker_max_photo_bytes);

        if self.max_photo_bytes > ceiling {
            return Err(BankConfigError::PhotoLimit {
                photo: self.max_photo_bytes,
                ceiling,
            });
        }

        Ok(())
    }
}
