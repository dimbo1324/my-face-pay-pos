use crate::problem::ProblemError;
use crate::problem::ProblemKind;
use axum::http::StatusCode;

/// Why the admin API refused a request. Each variant has a stable code (see
/// `contracts/openapi/admin-v1.yaml`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdminErrorKind {
    InvalidRequest,
    /// The connection carried no verified client certificate.
    Unauthenticated,
    /// A valid admin-CA certificate that no registered operator owns.
    OperatorUnknown,
    NotFound,
    DuplicateFingerprint,
    InvalidTransition,
    AttestationFailed,
    RateLimited,
    TemporarilyUnavailable,
}

impl ProblemKind for AdminErrorKind {
    fn status(self) -> StatusCode {
        match self {
            Self::InvalidRequest => StatusCode::BAD_REQUEST,
            Self::Unauthenticated => StatusCode::UNAUTHORIZED,
            Self::OperatorUnknown | Self::AttestationFailed => StatusCode::FORBIDDEN,
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::DuplicateFingerprint | Self::InvalidTransition => StatusCode::CONFLICT,
            Self::RateLimited => StatusCode::TOO_MANY_REQUESTS,
            Self::TemporarilyUnavailable => StatusCode::SERVICE_UNAVAILABLE,
        }
    }

    fn code(self) -> &'static str {
        match self {
            Self::InvalidRequest => "invalid_request",
            Self::Unauthenticated => "unauthenticated",
            Self::OperatorUnknown => "operator_unknown",
            Self::NotFound => "not_found",
            Self::DuplicateFingerprint => "duplicate_fingerprint",
            Self::InvalidTransition => "invalid_transition",
            Self::AttestationFailed => "attestation_failed",
            Self::RateLimited => "rate_limited",
            Self::TemporarilyUnavailable => "temporarily_unavailable",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::InvalidRequest => "The request is malformed",
            Self::Unauthenticated => "No client certificate",
            Self::OperatorUnknown => "The certificate belongs to no registered operator",
            Self::NotFound => "The requested resource was not found",
            Self::DuplicateFingerprint => "The certificate is already registered",
            Self::InvalidTransition => "The terminal cannot move to that state",
            Self::AttestationFailed => "Hardware key attestation failed",
            Self::RateLimited => "Too many requests",
            Self::TemporarilyUnavailable => "A dependency is unavailable",
        }
    }
}

/// A refusal of the admin API. The router stamps every answer with the request id, in the
/// body and in `X-Request-Id`.
pub type AdminError = ProblemError<AdminErrorKind>;
