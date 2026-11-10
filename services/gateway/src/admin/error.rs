use crate::problem::Problem;
use axum::Json;
use axum::http::HeaderValue;
use axum::http::StatusCode;
use axum::http::header;
use axum::response::IntoResponse;
use axum::response::Response;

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
    RateLimited,
    TemporarilyUnavailable,
}

impl AdminErrorKind {
    pub const fn status(self) -> StatusCode {
        match self {
            Self::InvalidRequest => StatusCode::BAD_REQUEST,
            Self::Unauthenticated => StatusCode::UNAUTHORIZED,
            Self::OperatorUnknown => StatusCode::FORBIDDEN,
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::DuplicateFingerprint | Self::InvalidTransition => StatusCode::CONFLICT,
            Self::RateLimited => StatusCode::TOO_MANY_REQUESTS,
            Self::TemporarilyUnavailable => StatusCode::SERVICE_UNAVAILABLE,
        }
    }

    pub const fn code(self) -> &'static str {
        match self {
            Self::InvalidRequest => "invalid_request",
            Self::Unauthenticated => "unauthenticated",
            Self::OperatorUnknown => "operator_unknown",
            Self::NotFound => "not_found",
            Self::DuplicateFingerprint => "duplicate_fingerprint",
            Self::InvalidTransition => "invalid_transition",
            Self::RateLimited => "rate_limited",
            Self::TemporarilyUnavailable => "temporarily_unavailable",
        }
    }

    const fn title(self) -> &'static str {
        match self {
            Self::InvalidRequest => "The request is malformed",
            Self::Unauthenticated => "No client certificate",
            Self::OperatorUnknown => "The certificate belongs to no registered operator",
            Self::NotFound => "No such tenant or terminal",
            Self::DuplicateFingerprint => "The certificate is already registered",
            Self::InvalidTransition => "The terminal cannot move to that state",
            Self::RateLimited => "Too many requests",
            Self::TemporarilyUnavailable => "A dependency is unavailable",
        }
    }
}

/// An error answer: a kind plus the request it belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminError {
    kind: AdminErrorKind,
    request_id: String,
    retry_after_seconds: Option<u64>,
}

impl AdminError {
    pub fn new(
        kind: AdminErrorKind,
        request_id: &str,
    ) -> Self {
        Self {
            kind,
            request_id: request_id.to_owned(),
            retry_after_seconds: None,
        }
    }

    #[must_use]
    pub fn retry_after(
        mut self,
        seconds: u64,
    ) -> Self {
        self.retry_after_seconds = Some(seconds);

        self
    }

    pub fn kind(&self) -> AdminErrorKind {
        self.kind
    }
}

impl IntoResponse for AdminError {
    fn into_response(self) -> Response {
        let problem = Problem {
            kind_uri: format!("urn:facepay:problem:{}", self.kind.code()),
            title: self.kind.title().to_owned(),
            status: self.kind.status().as_u16(),
            code: self.kind.code().to_owned(),
            request_id: Some(self.request_id.clone()),
            retry_after_seconds: self.retry_after_seconds,
        };
        let mut response = (self.kind.status(), Json(problem)).into_response();
        let headers = response.headers_mut();

        headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/problem+json"),
        );

        if let Ok(value) = HeaderValue::from_str(&self.request_id) {
            headers.insert("x-request-id", value);
        }

        if let Some(seconds) = self.retry_after_seconds {
            headers.insert(header::RETRY_AFTER, HeaderValue::from(seconds));
        }

        response
    }
}
