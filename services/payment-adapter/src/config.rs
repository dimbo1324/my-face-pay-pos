use serde::Deserialize;
use std::time::Duration;

/// Everything the service needs from its environment (`FACEPAY_PAYMENT_ADAPTER__*`). Nothing
/// has a default: a missing setting stops the service instead of guessing.
#[derive(Debug, Deserialize)]
pub struct ServiceConfig {
    pub nats_url: String,
    pub database_url: facepay_platform::Secret,
    pub processor_mode: ProcessorMode,
    /// Demand TLS on every link; without it the optional blocks below decide.
    #[serde(default)]
    pub require_tls: bool,
    /// CA and client certificate for NATS (`FACEPAY_PAYMENT_ADAPTER__TLS__*`).
    #[serde(default)]
    pub tls: Option<facepay_platform::TlsClientConfig>,
    #[serde(default)]
    pub nats_auth: Option<facepay_messaging::NatsAuth>,
    /// CA and client certificate for PostgreSQL (`...__DATABASE_TLS__*`).
    #[serde(default)]
    pub database_tls: Option<facepay_platform::TlsClientConfig>,
    /// Required when `processor_mode` is `bank`
    /// (`FACEPAY_PAYMENT_ADAPTER__BANK__SALE_SUBJECT`, and so on).
    pub bank: Option<BankConfig>,
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ProcessorMode {
    /// The customer's processing stand over NATS.
    Bank,
    /// Answers from the amount alone; exists only in debug builds with the `simulator`
    /// feature.
    Simulator,
}

/// How to reach the customer's processing stand. The interface is not agreed yet, so every
/// name and timeout is configuration.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct BankConfig {
    pub sale_subject: String,
    pub void_subject: String,
    pub status_subject: String,
    pub sale_timeout_ms: u64,
    pub void_timeout_ms: u64,
    pub status_timeout_ms: u64,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ConfigError {
    #[error("processor_mode `bank` needs the [bank] section")]
    BankSectionMissing,

    #[error(
        "the `simulator` processor is not compiled in; it exists only in debug builds with the `simulator` feature"
    )]
    SimulatorNotCompiled,

    #[error("bank subject `{0}` is not a plain NATS subject")]
    BadSubject(String),

    #[error("bank subject `{0}` collides with a FacePay subject")]
    OwnSubject(String),

    #[error("the three bank subjects must differ")]
    SubjectsNotDistinct,

    #[error("{0} must be between 1 and 120000 milliseconds")]
    BadTimeout(&'static str),
}

impl BankConfig {
    const MAX_TIMEOUT_MS: u64 = 120_000;

    /// Refuses a subject that could loop the adapter back into itself or into another
    /// service, and a timeout that is zero or absurd.
    pub fn validate(&self) -> Result<(), ConfigError> {
        let subjects = [&self.sale_subject, &self.void_subject, &self.status_subject];

        for subject in subjects {
            if !Self::is_plain_subject(subject) {
                return Err(ConfigError::BadSubject(subject.clone()));
            }

            if subject == "facepay" || subject.starts_with("facepay.") {
                return Err(ConfigError::OwnSubject(subject.clone()));
            }
        }

        if self.sale_subject == self.void_subject
            || self.sale_subject == self.status_subject
            || self.void_subject == self.status_subject
        {
            return Err(ConfigError::SubjectsNotDistinct);
        }

        for (name, millis) in [
            ("sale_timeout_ms", self.sale_timeout_ms),
            ("void_timeout_ms", self.void_timeout_ms),
            ("status_timeout_ms", self.status_timeout_ms),
        ] {
            if !(1..=Self::MAX_TIMEOUT_MS).contains(&millis) {
                return Err(ConfigError::BadTimeout(name));
            }
        }

        Ok(())
    }

    pub fn sale_timeout(&self) -> Duration {
        Duration::from_millis(self.sale_timeout_ms)
    }

    pub fn void_timeout(&self) -> Duration {
        Duration::from_millis(self.void_timeout_ms)
    }

    pub fn status_timeout(&self) -> Duration {
        Duration::from_millis(self.status_timeout_ms)
    }

    /// The longest of the three timeouts: the NATS request timeout of the adapter's transport
    /// must not be shorter, or the shorter one silently wins.
    pub fn longest_timeout(&self) -> Duration {
        self.sale_timeout()
            .max(self.void_timeout())
            .max(self.status_timeout())
    }

    fn is_plain_subject(subject: &str) -> bool {
        !subject.is_empty()
            && subject.len() <= 255
            && subject.split('.').all(|token| {
                !token.is_empty()
                    && token
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
            })
    }
}
