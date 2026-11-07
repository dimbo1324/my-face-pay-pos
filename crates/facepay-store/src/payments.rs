use crate::RegistryClock;
use crate::StoreError;
use async_trait::async_trait;
use std::collections::HashMap;
use std::sync::Mutex;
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

    /// The states a payment may be in just before it becomes `self`.
    pub const fn sources(self) -> &'static [Self] {
        match self {
            Self::Pending => &[],
            Self::Approved => &[Self::Pending, Self::Unknown, Self::VoidUnknown],
            Self::Declined => &[Self::Pending, Self::Unknown],
            Self::Unknown => &[Self::Pending],
            Self::VoidUnknown => &[Self::Approved],
            Self::Voided => &[Self::Approved, Self::VoidUnknown],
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

    /// Applies `update` if the payment is in a state that may become the new one, as one
    /// atomic step. `None` means the payment is missing or already moved on: nothing was
    /// written and the caller should read the payment again.
    async fn transition(
        &self,
        tenant_id: Uuid,
        payment_id: Uuid,
        update: &PaymentUpdate,
    ) -> Result<Option<PaymentRecord>, StoreError>;
}

/// [`PaymentStore`] in memory, for unit tests of the services that use it.
pub struct InMemoryPaymentStore {
    payments: Mutex<HashMap<Uuid, PaymentRecord>>,
    clock: RegistryClock,
}

impl std::fmt::Debug for InMemoryPaymentStore {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter.write_str("InMemoryPaymentStore")
    }
}

impl InMemoryPaymentStore {
    pub fn new(clock: RegistryClock) -> Self {
        Self {
            payments: Mutex::new(HashMap::new()),
            clock,
        }
    }

    fn lock(&self) -> Result<std::sync::MutexGuard<'_, HashMap<Uuid, PaymentRecord>>, StoreError> {
        self.payments
            .lock()
            .map_err(|_| StoreError::Database("lock poisoned".to_owned()))
    }
}

#[async_trait]
impl PaymentStore for InMemoryPaymentStore {
    async fn admit(
        &self,
        payment: &NewPayment,
    ) -> Result<Admission, StoreError> {
        let mut payments = self.lock()?;

        if let Some(existing) = payments.values().find(|record| {
            record.tenant_id == payment.tenant_id
                && record.idempotency_key == payment.idempotency_key
        }) {
            return Ok(if existing.request_hash == payment.request_hash {
                Admission::Existing(existing.clone())
            } else {
                Admission::Conflict
            });
        }

        let now = (self.clock)();
        let record = PaymentRecord {
            id: payment.id,
            tenant_id: payment.tenant_id,
            terminal_id: payment.terminal_id,
            user_id: payment.user_id,
            idempotency_key: payment.idempotency_key.clone(),
            request_hash: payment.request_hash.clone(),
            amount_minor: payment.amount_minor,
            currency: payment.currency,
            merchant_reference: payment.merchant_reference.clone(),
            status: PaymentStatus::Pending,
            reason: None,
            processor_reference: None,
            created_at_unix: now,
            updated_at_unix: now,
        };

        payments.insert(record.id, record.clone());

        Ok(Admission::Created(record))
    }

    async fn payment(
        &self,
        tenant_id: Uuid,
        payment_id: Uuid,
    ) -> Result<Option<PaymentRecord>, StoreError> {
        Ok(self
            .lock()?
            .get(&payment_id)
            .filter(|record| record.tenant_id == tenant_id)
            .cloned())
    }

    async fn transition(
        &self,
        tenant_id: Uuid,
        payment_id: Uuid,
        update: &PaymentUpdate,
    ) -> Result<Option<PaymentRecord>, StoreError> {
        let mut payments = self.lock()?;
        let Some(record) = payments
            .get_mut(&payment_id)
            .filter(|record| record.tenant_id == tenant_id)
        else {
            return Ok(None);
        };

        if !record.status.can_become(update.status) {
            return Ok(None);
        }

        record.status = update.status;
        record.reason = update.reason;

        if let Some(reference) = &update.processor_reference {
            record.processor_reference = Some(reference.clone());
        }

        record.updated_at_unix = (self.clock)();

        Ok(Some(record.clone()))
    }
}
