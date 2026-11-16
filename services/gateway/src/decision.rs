//! Identification decisions that authorise a payment (`docs/architecture/threat-model.md`,
//! section 4.6). The gateway writes one record when it answers `matched`; a payment names it by
//! the identification's request id and may spend it once.

use crate::problem::ApiErrorKind;
use facepay_messaging::Consumption;
use facepay_messaging::DecisionStore;
use facepay_store::TerminalRecord;
use serde::Deserialize;
use serde::Serialize;
use sha2::Digest;
use sha2::Sha256;
use std::fmt::Write as _;
use std::sync::Arc;
use uuid::Uuid;

/// How long after the identification a payment may still use it.
pub(crate) const DECISION_VALIDITY_SECONDS: i64 = 120;

/// How long after the spend the processor may still be answering the payment that spent the
/// decision, when nothing else is configured: the gateway's default `payment_timeout_ms`.
/// A retry of that payment is accepted for the decision window plus this time.
pub(crate) const DEFAULT_RESUME_GRACE_SECONDS: i64 = 30;

/// How long the memory of a spent decision is kept. It must outlive the decision, and it is
/// what lets a retried payment find its own earlier use of the decision.
pub(crate) const RECEIPT_TTL_SECONDS: u64 = 24 * 60 * 60;

/// What the gateway knew when it said `matched`. Only the gateway writes it.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DecisionRecord {
    tenant_id: Uuid,
    terminal_id: Uuid,
    user_id: Uuid,
    issued_at_unix: i64,
}

/// What a payment asks for, as the terminal stated it. A retry of the same payment must state
/// the same terms: a spent decision never authorises a different charge.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Terms<'a> {
    pub(crate) amount_minor: i64,
    pub(crate) currency: &'a str,
    pub(crate) reference: &'a str,
}

impl Terms<'_> {
    /// SHA-256 over the terms and the payer, hex. Every text is length-delimited, so no two
    /// different sets of terms share an encoding.
    fn digest(
        self,
        payer: Uuid,
    ) -> String {
        let mut hasher = Sha256::new();

        hasher.update(self.amount_minor.to_be_bytes());

        for text in [self.currency, self.reference] {
            hasher.update((text.len() as u64).to_be_bytes());
            hasher.update(text.as_bytes());
        }

        hasher.update(payer.as_bytes());

        hasher
            .finalize()
            .iter()
            .fold(String::with_capacity(64), |mut hex, byte| {
                let _ = write!(hex, "{byte:02x}");

                hex
            })
    }
}

/// One request to pay with a decision: which payment it is, what it asks for, and when.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Attempt<'a> {
    pub(crate) payment_request_id: Uuid,
    pub(crate) terms: Terms<'a>,
    pub(crate) now_unix: i64,
}

/// Who spent a decision, for whom, when and for what. The payer is kept here so that a retry
/// of the same payment, which may come after the decision itself has expired, still names the
/// same user. A receipt in an older format lacks `spent_at_unix` and `terms_digest`; the
/// defaults make it fail every retry check.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SpendReceipt {
    payment_request_id: Uuid,
    user_id: Uuid,
    #[serde(default)]
    spent_at_unix: i64,
    #[serde(default)]
    terms_digest: String,
}

/// Why a decision cannot pay. Each is audited under its own reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// No such decision for this terminal: never issued, issued to another terminal or tenant,
    /// or expired from the store.
    Unknown,
    Expired,
    /// Spent by another payment.
    Used,
}

impl Refusal {
    pub(crate) const fn audit_reason(self) -> &'static str {
        match self {
            Self::Unknown => "DECISION_MISMATCH",
            Self::Expired => "DECISION_EXPIRED",
            Self::Used => "DECISION_USED",
        }
    }
}

/// A decision a payment may go ahead with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Standing {
    /// Not spent yet; the payer is the user of the identification.
    Fresh { user_id: Uuid },
    /// Already spent by this very payment (a retry): the sale must be asked about again with
    /// the same key, never refused and never repeated blindly.
    Resumed { user_id: Uuid },
}

impl Standing {
    pub(crate) const fn user_id(self) -> Uuid {
        match self {
            Self::Fresh { user_id } | Self::Resumed { user_id } => user_id,
        }
    }
}

/// The gateway's rules for decisions over a [`DecisionStore`]: whose it is, how old it may be,
/// and that it is spent once.
pub(crate) struct DecisionLedger {
    store: Arc<dyn DecisionStore>,
    resume_window_seconds: i64,
}

impl DecisionLedger {
    pub(crate) fn new(store: Arc<dyn DecisionStore>) -> Self {
        Self {
            store,
            resume_window_seconds: DECISION_VALIDITY_SECONDS + DEFAULT_RESUME_GRACE_SECONDS,
        }
    }

    /// A retry of the payment that spent a decision is accepted for the decision window plus
    /// `payment_timeout` after the spend: the time the first attempt may still have been in
    /// flight at the processor.
    #[must_use]
    pub(crate) fn with_payment_timeout(
        mut self,
        payment_timeout: std::time::Duration,
    ) -> Self {
        let grace = i64::try_from(payment_timeout.as_secs().saturating_add(1)).unwrap_or(i64::MAX);

        self.resume_window_seconds = DECISION_VALIDITY_SECONDS.saturating_add(grace);
        self
    }

    /// The terminal and the identification form the key, so one terminal can neither read nor
    /// block, nor spend, the decision of another.
    fn key(
        terminal: &TerminalRecord,
        identification_request_id: Uuid,
    ) -> String {
        format!(
            "{}.{}.{identification_request_id}",
            terminal.tenant_id, terminal.id
        )
    }

    fn unavailable(error: &impl std::fmt::Display) -> ApiErrorKind {
        tracing::error!(%error, "decision store unavailable");

        ApiErrorKind::TemporarilyUnavailable
    }

    /// Records that this terminal was told `matched` for `user_id`. False when the request id
    /// already has a decision, which means the terminal reused it.
    pub(crate) async fn issue(
        &self,
        terminal: &TerminalRecord,
        identification_request_id: Uuid,
        user_id: Uuid,
        now_unix: i64,
    ) -> Result<bool, ApiErrorKind> {
        let record = serde_json::to_vec(&DecisionRecord {
            tenant_id: terminal.tenant_id,
            terminal_id: terminal.id,
            user_id,
            issued_at_unix: now_unix,
        })
        .map_err(|error| Self::unavailable(&error))?;

        self.store
            .issue(&Self::key(terminal, identification_request_id), record)
            .await
            .map_err(|error| Self::unavailable(&error))
    }

    /// Whether `payment_request_id` may pay with the identification, without spending it.
    pub(crate) async fn inspect(
        &self,
        terminal: &TerminalRecord,
        identification_request_id: Uuid,
        attempt: Attempt<'_>,
    ) -> Result<Result<Standing, Refusal>, ApiErrorKind> {
        let key = Self::key(terminal, identification_request_id);

        if let Some(receipt) = self
            .store
            .receipt(&key)
            .await
            .map_err(|error| Self::unavailable(&error))?
        {
            return Ok(self.judge_receipt(&receipt, attempt));
        }

        let Some(bytes) = self
            .store
            .lookup(&key)
            .await
            .map_err(|error| Self::unavailable(&error))?
        else {
            return Ok(Err(Refusal::Unknown));
        };
        let record: DecisionRecord = serde_json::from_slice(&bytes).map_err(|error| {
            tracing::error!(%error, "stored decision is unreadable");

            ApiErrorKind::TemporarilyUnavailable
        })?;

        if record.tenant_id != terminal.tenant_id || record.terminal_id != terminal.id {
            return Ok(Err(Refusal::Unknown));
        }

        if attempt.now_unix - record.issued_at_unix > DECISION_VALIDITY_SECONDS {
            return Ok(Err(Refusal::Expired));
        }

        Ok(Ok(Standing::Fresh {
            user_id: record.user_id,
        }))
    }

    /// Spends the decision for `payment_request_id`. Exactly one caller gets `Fresh`; the same
    /// payment asking again gets `Resumed`; anyone else is refused as `Used`.
    pub(crate) async fn spend(
        &self,
        terminal: &TerminalRecord,
        identification_request_id: Uuid,
        user_id: Uuid,
        attempt: Attempt<'_>,
    ) -> Result<Result<Standing, Refusal>, ApiErrorKind> {
        let receipt = serde_json::to_vec(&SpendReceipt {
            payment_request_id: attempt.payment_request_id,
            user_id,
            spent_at_unix: attempt.now_unix,
            terms_digest: attempt.terms.digest(user_id),
        })
        .map_err(|error| Self::unavailable(&error))?;

        match self
            .store
            .consume(&Self::key(terminal, identification_request_id), receipt)
            .await
            .map_err(|error| Self::unavailable(&error))?
        {
            Consumption::Taken => Ok(Ok(Standing::Fresh { user_id })),
            Consumption::AlreadyTaken(earlier) => Ok(self.judge_receipt(&earlier, attempt)),
        }
    }

    /// A retry resumes only when it is the same payment, within the resume window of the
    /// spend, for the same terms. A receipt that cannot be read, or is in an older format,
    /// is treated as somebody else's: never a green light.
    fn judge_receipt(
        &self,
        receipt: &[u8],
        attempt: Attempt<'_>,
    ) -> Result<Standing, Refusal> {
        let Ok(receipt) = serde_json::from_slice::<SpendReceipt>(receipt) else {
            return Err(Refusal::Used);
        };
        let age = attempt.now_unix.saturating_sub(receipt.spent_at_unix);

        if receipt.payment_request_id != attempt.payment_request_id
            || !(0..=self.resume_window_seconds).contains(&age)
            || receipt.terms_digest != attempt.terms.digest(receipt.user_id)
        {
            return Err(Refusal::Used);
        }

        Ok(Standing::Resumed {
            user_id: receipt.user_id,
        })
    }
}

#[cfg(test)]
#[path = "decision_tests.rs"]
mod tests;
