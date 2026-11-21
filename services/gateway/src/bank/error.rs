use crate::problem::ProblemError;
use crate::problem::ProblemKind;
use axum::http::StatusCode;

/// Why a bank-channel request was refused. Each variant has a stable machine-readable code
/// (see `contracts/openapi/bank-v1.yaml`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BankErrorKind {
    InvalidRequest,
    ApiKeyInvalid,
    EnrollmentNotFound,
    CustomerAlreadyEnrolled,
    FaceAlreadyEnrolled,
    IdempotencyKeyReused,
    PayloadTooLarge,
    ConsentRequired,
    InvalidImage,
    NoFace,
    SeveralFaces,
    Quality,
    Liveness,
    RateLimited,
    TemporarilyUnavailable,
}

impl ProblemKind for BankErrorKind {
    fn status(self) -> StatusCode {
        match self {
            Self::InvalidRequest => StatusCode::BAD_REQUEST,
            Self::ApiKeyInvalid => StatusCode::UNAUTHORIZED,
            Self::EnrollmentNotFound => StatusCode::NOT_FOUND,
            Self::CustomerAlreadyEnrolled
            | Self::FaceAlreadyEnrolled
            | Self::IdempotencyKeyReused => StatusCode::CONFLICT,
            Self::PayloadTooLarge => StatusCode::PAYLOAD_TOO_LARGE,
            Self::ConsentRequired
            | Self::InvalidImage
            | Self::NoFace
            | Self::SeveralFaces
            | Self::Quality
            | Self::Liveness => StatusCode::UNPROCESSABLE_ENTITY,
            Self::RateLimited => StatusCode::TOO_MANY_REQUESTS,
            Self::TemporarilyUnavailable => StatusCode::SERVICE_UNAVAILABLE,
        }
    }

    fn code(self) -> &'static str {
        match self {
            Self::InvalidRequest => "invalid_request",
            Self::ApiKeyInvalid => "api_key_invalid",
            Self::EnrollmentNotFound => "enrollment_not_found",
            Self::CustomerAlreadyEnrolled => "customer_already_enrolled",
            Self::FaceAlreadyEnrolled => "face_already_enrolled",
            Self::IdempotencyKeyReused => "idempotency_key_reused",
            Self::PayloadTooLarge => "payload_too_large",
            Self::ConsentRequired => "consent_required",
            Self::InvalidImage => "invalid_image",
            Self::NoFace => "no_face",
            Self::SeveralFaces => "several_faces",
            Self::Quality => "quality",
            Self::Liveness => "liveness",
            Self::RateLimited => "rate_limited",
            Self::TemporarilyUnavailable => "temporarily_unavailable",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::InvalidRequest => "The request is malformed",
            Self::ApiKeyInvalid => "The API key is missing or wrong",
            Self::EnrollmentNotFound => "The customer is not enrolled",
            Self::CustomerAlreadyEnrolled => "The customer reference is already enrolled",
            Self::FaceAlreadyEnrolled => "This face is already enrolled",
            Self::IdempotencyKeyReused => "The idempotency key belongs to another request",
            Self::PayloadTooLarge => "The request body is too large",
            Self::ConsentRequired => "The customer's consent is required",
            Self::InvalidImage => "The photo cannot be decoded or exceeds the limits",
            Self::NoFace => "No face was found in the photo",
            Self::SeveralFaces => "Several faces were found in the photo",
            Self::Quality => "The face is too small, too blurred or too uncertain",
            Self::Liveness => "The face could not be confirmed as live",
            Self::RateLimited => "Too many requests",
            Self::TemporarilyUnavailable => "A dependency is unavailable",
        }
    }
}

/// A refusal of a bank-channel request. It never carries a stack trace, SQL or biometric
/// value.
pub type BankError = ProblemError<BankErrorKind>;
