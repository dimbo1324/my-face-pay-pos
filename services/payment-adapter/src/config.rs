use facepay_store::Currency;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::time::Duration;

/// Everything the service needs from its environment (`FACEPAY_PAYMENT_ADAPTER__*`). The
/// links (`nats_url`, `database_url`) and `processor_mode` have no default: a missing one stops
/// the service instead of guessing. TLS and authentication are off unless set; the reconciler
/// (off), the simulator's opening balances and its bank screen (off) have documented defaults.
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
    /// The background reconciler of stuck payments (`FACEPAY_PAYMENT_ADAPTER__RECONCILER__*`).
    /// Off unless enabled explicitly.
    #[serde(default)]
    pub reconciler: ReconcilerConfig,
    /// The demo accounts and the bank screen of the simulator
    /// (`FACEPAY_PAYMENT_ADAPTER__SIMULATOR__*`); read only when `processor_mode` is `simulator`.
    #[serde(default)]
    pub simulator: SimulatorConfig,
}

/// The balance every payer's demo account opens with, per currency, in minor units. Demo
/// money only: the simulator exists in debug builds and moves nothing. A currency not named
/// here opens with its registry default ([`Currency::demo_opening_balance_minor`]).
#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct SimulatorConfig {
    /// Overrides by ISO code, in any letter case:
    /// `FACEPAY_PAYMENT_ADAPTER__SIMULATOR__OPENING_BALANCES_MINOR__RUB=500000`.
    pub opening_balances_minor: BTreeMap<String, i64>,
    /// Where the bank screen listens (`...__SIMULATOR__SCREEN_BIND_ADDRESS=127.0.0.1:8085`): a
    /// read-only page of the simulated ledger for the presenter's laptop, never for a
    /// terminal. Off when unset, and never served unless the simulator is the processor.
    pub screen_bind_address: Option<SocketAddr>,
}

impl SimulatorConfig {
    /// An unknown currency would be a typo that silently changes nothing; a negative opening
    /// balance would make every sale a decline.
    pub fn validate(&self) -> Result<(), ConfigError> {
        for (code, balance) in &self.opening_balances_minor {
            if Currency::parse(&code.to_ascii_uppercase()).is_none() || *balance < 0 {
                return Err(ConfigError::BadSimulator);
            }
        }

        Ok(())
    }

    /// The opening balance of `currency`: the override, or the registry default.
    pub fn opening_balance_minor(
        &self,
        currency: Currency,
    ) -> i64 {
        self.opening_balances_minor
            .iter()
            .find(|(code, _)| code.eq_ignore_ascii_case(currency.code()))
            .map_or(currency.demo_opening_balance_minor(), |(_, balance)| {
                *balance
            })
    }
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ProcessorMode {
    /// A processing stand over NATS with a placeholder JSON format. The customer's
    /// ISO 8583 host-to-host processing (D-22) will be a mode of its own.
    Bank,
    /// Demo accounts with a balance per payer and currency; exists only in debug builds with
    /// the `simulator` feature. The processor of the MVP demo.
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

/// How the reconciler looks for payments left `pending`, `unknown` or `void_unknown`. It only
/// ever asks the processor for a status; it never sends a sale or a void. The processor's
/// interface is not agreed yet, so it is off until an operator turns it on.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ReconcilerConfig {
    pub enabled: bool,
    /// Pause between two passes.
    pub interval_secs: u64,
    /// A payment is left alone until its status is this old, so a sale still in flight is
    /// not second-guessed. Keep it above the gateway's payment timeout and the bank timeouts.
    pub grace_secs: u64,
    /// Pause before the same payment is asked about again; also the lease between instances.
    pub retry_after_secs: u64,
    /// Payments looked at per pass.
    pub batch_size: u32,
    /// Status queries per payment before it is given up and reported to an operator.
    pub max_attempts: u32,
    /// Age after which a payment is given up whatever the attempts.
    pub max_age_secs: u64,
    /// The gateway's own timeout for a payment request. The adapter cannot read it, so it is
    /// stated here; `grace_secs` must outlast it plus the longest bank timeout, otherwise a
    /// status query could overtake a sale that is still in flight.
    pub gateway_payment_timeout_ms: u64,
}

impl Default for ReconcilerConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            interval_secs: 30,
            grace_secs: 120,
            retry_after_secs: 300,
            batch_size: 20,
            max_attempts: 48,
            max_age_secs: 86_400,
            gateway_payment_timeout_ms: 30_000,
        }
    }
}

impl ReconcilerConfig {
    const MAX_SECS: u64 = 31_536_000;

    /// Refuses values that would make the reconciler spin, never look, or look forever.
    pub fn validate(&self) -> Result<(), ConfigError> {
        for (name, value) in [
            ("interval_secs", self.interval_secs),
            ("grace_secs", self.grace_secs),
            ("retry_after_secs", self.retry_after_secs),
            ("max_age_secs", self.max_age_secs),
        ] {
            if !(1..=Self::MAX_SECS).contains(&value) {
                return Err(ConfigError::BadReconciler(name));
            }
        }

        if !(1..=1_000).contains(&self.batch_size) {
            return Err(ConfigError::BadReconciler("batch_size"));
        }

        if !(1..=10_000).contains(&self.max_attempts) {
            return Err(ConfigError::BadReconciler("max_attempts"));
        }

        if !(1..=Self::MAX_SECS * 1_000).contains(&self.gateway_payment_timeout_ms) {
            return Err(ConfigError::BadReconciler("gateway_payment_timeout_ms"));
        }

        if self.max_age_secs <= self.grace_secs {
            return Err(ConfigError::BadReconciler("max_age_secs"));
        }

        Ok(())
    }

    /// `validate`, plus the tie between the grace period and the processor: the grace must be
    /// strictly longer than the slowest bank call and the gateway's payment timeout together,
    /// so a status query never races a sale still in flight.
    pub fn validate_against(
        &self,
        bank: Option<&BankConfig>,
    ) -> Result<(), ConfigError> {
        self.validate()?;

        let Some(bank) = bank else {
            return Ok(());
        };
        let in_flight_ms =
            u128::from(self.gateway_payment_timeout_ms) + bank.longest_timeout().as_millis();

        if u128::from(self.grace_secs) * 1_000 <= in_flight_ms {
            return Err(ConfigError::GraceTooShort {
                grace_secs: self.grace_secs,
                required_ms: in_flight_ms,
            });
        }

        Ok(())
    }

    pub fn interval(&self) -> Duration {
        Duration::from_secs(self.interval_secs)
    }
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

    #[error("reconciler setting `{0}` is out of range")]
    BadReconciler(&'static str),

    #[error("a simulator opening balance names an unknown currency or is negative")]
    BadSimulator,

    #[error(
        "reconciler grace_secs ({grace_secs} s) must exceed the slowest bank timeout plus \
         the gateway payment timeout ({required_ms} ms)"
    )]
    GraceTooShort { grace_secs: u64, required_ms: u128 },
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
