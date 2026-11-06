use crate::problem::Problem;
use axum::Json;
use axum::http::HeaderValue;
use axum::http::StatusCode;
use axum::http::header;
use axum::response::IntoResponse;
use axum::response::Response;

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

impl BankErrorKind {
    pub const fn status(self) -> StatusCode {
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

    pub const fn code(self) -> &'static str {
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

    const fn title(self) -> &'static str {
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

/// A refusal of a bank-channel request: a kind plus the request it belongs to. It becomes an
/// RFC 9457 problem document and never carries a stack trace, SQL or biometric value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BankError {
    kind: BankErrorKind,
    request_id: Option<String>,
    retry_after_seconds: Option<u64>,
}

impl BankError {
    pub fn new(kind: BankErrorKind) -> Self {
        Self {
            kind,
            request_id: None,
            retry_after_seconds: None,
        }
    }

    #[must_use]
    pub fn for_request(
        mut self,
        request_id: &str,
    ) -> Self {
        self.request_id = Some(request_id.to_owned());

        self
    }

    #[must_use]
    pub fn retry_after(
        mut self,
        seconds: u64,
    ) -> Self {
        self.retry_after_seconds = Some(seconds);

        self
    }

    pub fn kind(&self) -> BankErrorKind {
        self.kind
    }

    pub fn problem(&self) -> Problem {
        Problem {
            kind_uri: format!("urn:facepay:problem:{}", self.kind.code()),
            title: self.kind.title().to_owned(),
            status: self.kind.status().as_u16(),
            code: self.kind.code().to_owned(),
            request_id: self.request_id.clone(),
            retry_after_seconds: self.retry_after_seconds,
        }
    }
}

impl IntoResponse for BankError {
    fn into_response(self) -> Response {
        let mut response = (self.kind.status(), Json(self.problem())).into_response();

        response.headers_mut().insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/problem+json"),
        );

        if let Some(seconds) = self.retry_after_seconds {
            response
                .headers_mut()
                .insert(header::RETRY_AFTER, HeaderValue::from(seconds));
        }

        response
    }
}
