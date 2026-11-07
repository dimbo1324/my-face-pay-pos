use async_trait::async_trait;
use facepay_store::Currency;
use facepay_store::PaymentReason;
use uuid::Uuid;

/// A charge to ask the processor for. `payment_id` is the processor's own idempotency key:
/// asking twice with it must not charge twice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaleOrder {
    pub payment_id: Uuid,
    pub tenant_id: Uuid,
    pub terminal_id: Uuid,
    pub user_id: Uuid,
    pub amount_minor: i64,
    pub currency: Currency,
    pub merchant_reference: Option<String>,
}

/// What the processor said about a sale. Only [`SaleVerdict::Approved`] is an approval;
/// whatever cannot be read as one of the other answers is [`SaleVerdict::Unknown`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaleVerdict {
    Approved {
        processor_reference: String,
    },
    Declined {
        reason: PaymentReason,
        processor_reference: Option<String>,
    },
    /// The request provably never reached the processor, so nothing was charged.
    Unavailable,
    /// No answer, a late answer or an answer that could not be understood: a charge may
    /// exist.
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoidOrder {
    pub payment_id: Uuid,
    pub processor_reference: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoidVerdict {
    Voided,
    /// The processor said the sale cannot be voided; it stands.
    Refused,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusQuery {
    pub payment_id: Uuid,
    pub processor_reference: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatusVerdict {
    Approved {
        processor_reference: String,
    },
    Declined {
        reason: PaymentReason,
    },
    Voided,
    /// The processor has never seen the payment. This does not prove the sale never
    /// reached it, so it never turns an unknown payment into a decline.
    NotFound,
    Unknown,
}

/// The payment processor behind the adapter. Implementations never fail with an error:
/// every failure is a verdict that says what is and is not known, so a caller cannot
/// forget to handle it or mistake it for success.
#[async_trait]
pub trait PaymentProcessor: Send + Sync + std::fmt::Debug + 'static {
    async fn sale(
        &self,
        order: &SaleOrder,
    ) -> SaleVerdict;

    async fn void(
        &self,
        order: &VoidOrder,
    ) -> VoidVerdict;

    async fn status(
        &self,
        query: &StatusQuery,
    ) -> StatusVerdict;
}
