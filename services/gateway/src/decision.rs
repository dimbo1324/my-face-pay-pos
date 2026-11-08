//! Identification decisions that authorise a payment (`docs/architecture/threat-model.md`,
//! section 4.6). The gateway writes one record when it answers `matched`; a payment names it by
//! the identification's request id and may spend it once.

use crate::problem::ApiErrorKind;
use facepay_messaging::Consumption;
use facepay_messaging::DecisionStore;
use facepay_store::TerminalRecord;
use serde::Deserialize;
use serde::Serialize;
use std::sync::Arc;
use uuid::Uuid;

/// How long after the identification a payment may still use it.
pub(crate) const DECISION_VALIDITY_SECONDS: i64 = 120;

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

/// Who spent a decision, and for whom. The payer is kept here so that a retry of the same
/// payment, which may come after the decision itself has expired, still names the same user.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SpendReceipt {
    payment_request_id: Uuid,
    user_id: Uuid,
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
}

impl DecisionLedger {
    pub(crate) fn new(store: Arc<dyn DecisionStore>) -> Self {
        Self { store }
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
        payment_request_id: Uuid,
        now_unix: i64,
    ) -> Result<Result<Standing, Refusal>, ApiErrorKind> {
        let key = Self::key(terminal, identification_request_id);

        if let Some(receipt) = self
            .store
            .receipt(&key)
            .await
            .map_err(|error| Self::unavailable(&error))?
        {
            return Ok(Self::judge_receipt(&receipt, payment_request_id));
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

        if now_unix - record.issued_at_unix > DECISION_VALIDITY_SECONDS {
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
        payment_request_id: Uuid,
        user_id: Uuid,
    ) -> Result<Result<Standing, Refusal>, ApiErrorKind> {
        let receipt = serde_json::to_vec(&SpendReceipt {
            payment_request_id,
            user_id,
        })
        .map_err(|error| Self::unavailable(&error))?;

        match self
            .store
            .consume(&Self::key(terminal, identification_request_id), receipt)
            .await
            .map_err(|error| Self::unavailable(&error))?
        {
            Consumption::Taken => Ok(Ok(Standing::Fresh { user_id })),
            Consumption::AlreadyTaken(earlier) => {
                Ok(Self::judge_receipt(&earlier, payment_request_id))
            }
        }
    }

    /// A receipt that cannot be read is treated as somebody else's: never a green light.
    fn judge_receipt(
        receipt: &[u8],
        payment_request_id: Uuid,
    ) -> Result<Standing, Refusal> {
        match serde_json::from_slice::<SpendReceipt>(receipt) {
            Ok(receipt) if receipt.payment_request_id == payment_request_id => {
                Ok(Standing::Resumed {
                    user_id: receipt.user_id,
                })
            }
            _ => Err(Refusal::Used),
        }
    }
}
