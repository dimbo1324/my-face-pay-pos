use crate::StoreError;
use crate::Trace;
use async_trait::async_trait;
use uuid::Uuid;

/// Currencies a payment may be made in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Currency {
    Uyu,
    Usd,
}

impl Currency {
    pub fn parse(code: &str) -> Option<Self> {
        match code {
            "UYU" => Some(Self::Uyu),
            "USD" => Some(Self::Usd),
            _ => None,
        }
    }

    pub const fn code(self) -> &'static str {
        match self {
            Self::Uyu => "UYU",
            Self::Usd => "USD",
        }
    }
}

/// Where a payment stands. Only [`PaymentStatus::Approved`] means money was taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaymentStatus {
    /// Stored before the processor is asked. A row found in this state after the call had
    /// to finish was interrupted: the charge may exist, so it counts as unknown.
    Pending,
    Approved,
    Declined,
    /// The processor did not answer or answered unintelligibly.
    Unknown,
    /// A void was sent and its answer is not known.
    VoidUnknown,
    Voided,
}

impl PaymentStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Approved => "approved",
            Self::Declined => "declined",
            Self::Unknown => "unknown",
            Self::VoidUnknown => "void_unknown",
            Self::Voided => "voided",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        [
            Self::Pending,
            Self::Approved,
            Self::Declined,
            Self::Unknown,
            Self::VoidUnknown,
            Self::Voided,
        ]
        .into_iter()
        .find(|status| status.as_str() == text)
    }

    /// The states a payment may be in just before it becomes `self`. The `payments_guard`
    /// trigger enforces the same table; a change here needs a migration there.
    pub const fn sources(self) -> &'static [Self] {
        match self {
            Self::Pending => &[],
            Self::Approved => &[Self::Pending, Self::Unknown, Self::VoidUnknown],
            Self::Declined => &[Self::Pending, Self::Unknown],
            Self::Unknown => &[Self::Pending],
            Self::VoidUnknown => &[Self::Approved],
            Self::Voided => &[Self::VoidUnknown],
        }
    }

    pub fn can_become(
        self,
        next: Self,
    ) -> bool {
        next.sources().contains(&self)
    }

    /// A payment whose outcome is not settled and must be resolved with the processor.
    pub const fn is_unresolved(self) -> bool {
        matches!(self, Self::Pending | Self::Unknown | Self::VoidUnknown)
    }
}

/// Why a payment was declined.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaymentReason {
    InsufficientFunds,
    NotPermitted,
    LimitExceeded,
    ProcessorUnavailable,
    InvalidRequest,
}

impl PaymentReason {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::InsufficientFunds => "insufficient_funds",
            Self::NotPermitted => "not_permitted",
            Self::LimitExceeded => "limit_exceeded",
            Self::ProcessorUnavailable => "processor_unavailable",
            Self::InvalidRequest => "invalid_request",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        [
            Self::InsufficientFunds,
            Self::NotPermitted,
            Self::LimitExceeded,
            Self::ProcessorUnavailable,
            Self::InvalidRequest,
        ]
        .into_iter()
        .find(|reason| reason.as_str() == text)
    }
}

/// A sale to record. The caller picks the id, so a payment can be referred to (for example
/// as the processor's own idempotency key) before the row exists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewPayment {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub terminal_id: Uuid,
    pub user_id: Uuid,
    pub idempotency_key: String,
    /// SHA-256 of the request fields, lower-case hex.
    pub request_hash: String,
    pub amount_minor: i64,
    pub currency: Currency,
    pub merchant_reference: Option<String>,
    /// Written in the same INSERT as `pending`, so it exists before anything is sent.
    pub trace: Option<Trace>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaymentRecord {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub terminal_id: Uuid,
    pub user_id: Uuid,
    pub idempotency_key: String,
    pub request_hash: String,
    pub amount_minor: i64,
    pub currency: Currency,
    pub merchant_reference: Option<String>,
    /// Set when the processor is settled by reversal; read back to build the reversal.
    pub trace: Option<Trace>,
    pub status: PaymentStatus,
    pub reason: Option<PaymentReason>,
    pub processor_reference: Option<String>,
    pub created_at_unix: i64,
    pub updated_at_unix: i64,
}

/// What a payment becomes. The constructors keep a reason present exactly for a decline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaymentUpdate {
    status: PaymentStatus,
    reason: Option<PaymentReason>,
    processor_reference: Option<String>,
}

impl PaymentUpdate {
    pub fn approved(processor_reference: Option<String>) -> Self {
        Self {
            status: PaymentStatus::Approved,
            reason: None,
            processor_reference,
        }
    }

    pub fn declined(
        reason: PaymentReason,
        processor_reference: Option<String>,
    ) -> Self {
        Self {
            status: PaymentStatus::Declined,
            reason: Some(reason),
            processor_reference,
        }
    }

    pub fn unknown() -> Self {
        Self::without_detail(PaymentStatus::Unknown)
    }

    pub fn void_unknown() -> Self {
        Self::without_detail(PaymentStatus::VoidUnknown)
    }

    pub fn voided() -> Self {
        Self::without_detail(PaymentStatus::Voided)
    }

    fn without_detail(status: PaymentStatus) -> Self {
        Self {
            status,
            reason: None,
            processor_reference: None,
        }
    }

    pub const fn status(&self) -> PaymentStatus {
        self.status
    }

    pub const fn reason(&self) -> Option<PaymentReason> {
        self.reason
    }

    pub fn processor_reference(&self) -> Option<&str> {
        self.processor_reference.as_deref()
    }
}

/// Which unresolved payments the reconciler may look at, and how long to leave one alone
/// after looking. All times are Unix seconds; the caller owns the clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReconcileWindow {
    pub now_unix: i64,
    /// Only payments whose status last changed at least this long ago are looked at, so a
    /// sale still in flight is left to the request that started it.
    pub grace_secs: i64,
    /// A payment that was looked at is not looked at again for this long. This is also the
    /// lease that keeps two callers off the same payment.
    pub retry_after_secs: i64,
    /// At most this many looks per status; after that the payment is given up.
    pub max_attempts: u32,
    /// A payment older than this is given up, whatever the attempts.
    pub max_age_secs: i64,
    /// At most this many payments per claim.
    pub limit: u32,
}

impl ReconcileWindow {
    /// A payment whose status last changed at or before this moment is past the grace period.
    pub const fn grace_ends_unix(&self) -> i64 {
        self.now_unix.saturating_sub(self.grace_secs)
    }

    /// A payment whose status last changed at or before this moment is too old to be retried.
    pub const fn too_old_unix(&self) -> i64 {
        self.now_unix.saturating_sub(self.max_age_secs)
    }

    /// The moment a payment claimed now may be offered again.
    pub const fn lease_ends_unix(&self) -> i64 {
        self.now_unix.saturating_add(self.retry_after_secs)
    }
}

/// How many payments sit in each uncertain status past a moment, given up or not: the
/// payments an operator has to watch.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct StuckPayments {
    pub pending: u64,
    pub unknown: u64,
    pub void_unknown: u64,
}

/// An unresolved payment together with how many times the reconciler has looked at it
/// (including the look just claimed).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReconcileItem {
    pub record: PaymentRecord,
    pub attempts: u32,
}

/// The answer to recording a sale.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Admission {
    /// A new `pending` row was written: this caller may ask the processor.
    Created(PaymentRecord),
    /// The idempotency key was already used for the same request: report what is stored.
    Existing(PaymentRecord),
    /// The idempotency key was already used for a different request.
    Conflict,
}

/// Payments with idempotency and a guarded state machine. Postgres is the production
/// implementation; [`InMemoryPaymentStore`] serves unit tests.
#[async_trait]
pub trait PaymentStore: Send + Sync + 'static {
    /// Writes a `pending` row, or finds the row that already has this tenant and key.
    async fn admit(
        &self,
        payment: &NewPayment,
    ) -> Result<Admission, StoreError>;

    async fn payment(
        &self,
        tenant_id: Uuid,
        payment_id: Uuid,
    ) -> Result<Option<PaymentRecord>, StoreError>;

    /// The payment recorded under this tenant and idempotency key, if any. Never writes.
    async fn payment_by_key(
        &self,
        tenant_id: Uuid,
        idempotency_key: &str,
    ) -> Result<Option<PaymentRecord>, StoreError>;

    /// Applies `update` if the payment is in a state that may become the new one, as one
    /// atomic step. `None` means the payment is missing or already moved on: nothing was
    /// written and the caller should read the payment again.
    async fn transition(
        &self,
        tenant_id: Uuid,
        payment_id: Uuid,
        update: &PaymentUpdate,
    ) -> Result<Option<PaymentRecord>, StoreError>;

    /// Atomically leases up to `window.limit` unresolved payments that are due for a look:
    /// each one gets its attempt count raised and is not offered again before
    /// `window.retry_after_secs` has passed, so concurrent callers never receive the same
    /// payment. Payments that were given up, ran out of attempts or are too old are not
    /// offered. Never changes the status.
    async fn claim_unresolved(
        &self,
        window: &ReconcileWindow,
    ) -> Result<Vec<ReconcileItem>, StoreError>;

    /// Marks, once, the unresolved payments that ran out of attempts or are too old and are
    /// not leased, and returns exactly those that were newly marked. They keep their
    /// uncertain status; this only tells an operator they need attention.
    async fn give_up_unresolved(
        &self,
        window: &ReconcileWindow,
    ) -> Result<Vec<ReconcileItem>, StoreError>;

    /// Counts the payments in `pending`, `unknown` or `void_unknown` whose status has not
    /// changed since `unchanged_since_unix` or earlier, per status. Never writes; for
    /// monitoring.
    async fn count_stuck(
        &self,
        unchanged_since_unix: i64,
    ) -> Result<StuckPayments, StoreError>;
}

#[cfg(test)]
mod tests {
    use super::PaymentStatus;

    const ALL: [PaymentStatus; 6] = [
        PaymentStatus::Pending,
        PaymentStatus::Approved,
        PaymentStatus::Declined,
        PaymentStatus::Unknown,
        PaymentStatus::VoidUnknown,
        PaymentStatus::Voided,
    ];

    #[test]
    fn a_sale_is_voided_only_through_a_recorded_void() {
        assert!(PaymentStatus::Approved.can_become(PaymentStatus::VoidUnknown));
        assert!(PaymentStatus::VoidUnknown.can_become(PaymentStatus::Voided));
        assert!(PaymentStatus::VoidUnknown.can_become(PaymentStatus::Approved));
        assert!(!PaymentStatus::Approved.can_become(PaymentStatus::Voided));
    }

    #[test]
    fn declined_and_voided_are_final_and_nothing_returns_to_pending() {
        for next in ALL {
            assert!(
                !PaymentStatus::Declined.can_become(next),
                "declined -> {next:?}"
            );
            assert!(
                !PaymentStatus::Voided.can_become(next),
                "voided -> {next:?}"
            );
        }

        for from in ALL {
            assert!(
                !from.can_become(PaymentStatus::Pending),
                "{from:?} -> pending"
            );
        }
    }
}
