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
    /// Set when the implementation settles unknowns by reversal ([`Resolution::Reversal`]);
    /// stored before the sale is sent.
    pub trace: Option<Trace>,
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

/// The systems trace audit number of an ISO 8583 message (field 11): six digits, never zero.
/// The processor and the adapter name a transaction by it, so a reversal can be built for a
/// sale whose answer was lost.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stan(u32);

impl Stan {
    pub const MAX: u32 = 999_999;

    /// `None` for zero or a number of more than six digits.
    pub const fn new(number: u32) -> Option<Self> {
        if number == 0 || number > Self::MAX {
            None
        } else {
            Some(Self(number))
        }
    }

    pub const fn get(self) -> u32 {
        self.0
    }

    /// The field as it goes on the wire: six digits, zero-padded.
    pub fn field(self) -> String {
        format!("{:06}", self.0)
    }
}

/// What identifies one message of a transaction at the processor, fixed and stored before the
/// message is sent (a reversal needs it exactly when no answer came back).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Trace {
    pub stan: Stan,
    /// Transmission time, Unix seconds (field 7 is derived from it).
    pub transmitted_at_unix: i64,
}

/// How an implementation settles a sale whose outcome is unknown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolution {
    /// Ask the processor where the payment stands ([`PaymentProcessor::status`]).
    StatusQuery,
    /// Send a reversal of the original message until the processor confirms it
    /// ([`PaymentProcessor::reverse`]). Only an implementation that can reverse may say so.
    Reversal,
}

/// A reversal of a sale or a void whose answer never came back, built from what was stored
/// before it was sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReversalOrder {
    pub payment_id: Uuid,
    pub processor_reference: Option<String>,
    pub trace: Option<Trace>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReversalVerdict {
    /// The processor confirmed that nothing is charged any more.
    Reversed,
    /// The processor refused: the original stands, or cannot be reversed.
    Refused,
    /// No answer, a late answer or one that could not be understood: send it again.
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

    /// Reverses a sale or a void whose answer was lost. The default is `Unknown`: an
    /// implementation that cannot reverse says nothing, and the caller keeps the payment
    /// unresolved instead of treating the silence as a reversal.
    async fn reverse(
        &self,
        _order: &ReversalOrder,
    ) -> ReversalVerdict {
        ReversalVerdict::Unknown
    }

    /// How this implementation settles a sale of unknown outcome.
    fn resolution(&self) -> Resolution {
        Resolution::StatusQuery
    }

    /// Whether a message can be sent now (an open link, a signed-on session). `false` lets the
    /// adapter answer `unavailable` without opening anything. Not a health check of the host.
    async fn ready(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trace_number_has_six_digits_and_is_never_zero() {
        assert_eq!(Stan::new(0), None);
        assert_eq!(Stan::new(1_000_000), None);
        assert_eq!(Stan::new(1).map(Stan::get), Some(1));
        assert_eq!(Stan::new(999_999).map(Stan::get), Some(999_999));
    }

    #[test]
    fn the_wire_field_is_zero_padded_to_six_digits() {
        assert_eq!(Stan::new(42).unwrap().field(), "000042");
        assert_eq!(Stan::new(999_999).unwrap().field(), "999999");
    }

    #[derive(Debug)]
    struct Bare;

    #[async_trait]
    impl PaymentProcessor for Bare {
        async fn sale(
            &self,
            _order: &SaleOrder,
        ) -> SaleVerdict {
            SaleVerdict::Unknown
        }

        async fn void(
            &self,
            _order: &VoidOrder,
        ) -> VoidVerdict {
            VoidVerdict::Unknown
        }

        async fn status(
            &self,
            _query: &StatusQuery,
        ) -> StatusVerdict {
            StatusVerdict::Unknown
        }
    }

    #[tokio::test]
    async fn an_implementation_that_says_nothing_cannot_reverse_and_asks_for_status() {
        let order = ReversalOrder {
            payment_id: Uuid::from_u128(1),
            processor_reference: None,
            trace: None,
        };

        assert_eq!(Bare.reverse(&order).await, ReversalVerdict::Unknown);
        assert_eq!(Bare.resolution(), Resolution::StatusQuery);
        assert!(Bare.ready().await);
    }
}
