use facepay_proto::facepay::payments::v1::DeclineReason;
use facepay_proto::facepay::payments::v1::PaymentStatus as WireStatus;
use facepay_store::PaymentReason;
use facepay_store::PaymentStatus;

/// The status a caller sees. A `pending` row is a sale that may have reached the processor,
/// so it reads as unknown.
pub(crate) fn status(status: PaymentStatus) -> WireStatus {
    match status {
        PaymentStatus::Approved => WireStatus::Approved,
        PaymentStatus::Declined => WireStatus::Declined,
        PaymentStatus::Pending | PaymentStatus::Unknown => WireStatus::Unknown,
        PaymentStatus::VoidUnknown => WireStatus::VoidUnknown,
        PaymentStatus::Voided => WireStatus::Voided,
    }
}

pub(crate) fn reason(reason: Option<PaymentReason>) -> DeclineReason {
    match reason {
        None => DeclineReason::Unspecified,
        Some(PaymentReason::InsufficientFunds) => DeclineReason::InsufficientFunds,
        Some(PaymentReason::NotPermitted) => DeclineReason::NotPermitted,
        Some(PaymentReason::LimitExceeded) => DeclineReason::LimitExceeded,
        Some(PaymentReason::ProcessorUnavailable) => DeclineReason::ProcessorUnavailable,
        Some(PaymentReason::InvalidRequest) => DeclineReason::InvalidRequest,
    }
}
