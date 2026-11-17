use axum::Json;
use axum::http::HeaderValue;
use axum::http::StatusCode;
use axum::http::header;
use axum::response::IntoResponse;
use axum::response::Response;
use serde::Serialize;

/// Why a request was refused before or instead of reaching a decision. Each variant has a
/// stable machine-readable code (see the OpenAPI contract).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApiErrorKind {
    InvalidRequest,
    TerminalUnauthorized,
    TerminalForbidden,
    RequestReplayed,
    IdempotencyKeyReused,
    PayloadTooLarge,
    RateLimited,
    TemporarilyUnavailable,
    /// The gateway requires the customer's consent on an enrollment and none was sent.
    ConsentRequired,
}

impl ApiErrorKind {
    pub const fn status(self) -> StatusCode {
        match self {
            Self::InvalidRequest => StatusCode::BAD_REQUEST,
            Self::TerminalUnauthorized => StatusCode::UNAUTHORIZED,
            Self::TerminalForbidden => StatusCode::FORBIDDEN,
            Self::RequestReplayed | Self::IdempotencyKeyReused => StatusCode::CONFLICT,
            Self::PayloadTooLarge => StatusCode::PAYLOAD_TOO_LARGE,
            Self::RateLimited => StatusCode::TOO_MANY_REQUESTS,
            Self::TemporarilyUnavailable => StatusCode::SERVICE_UNAVAILABLE,
            Self::ConsentRequired => StatusCode::UNPROCESSABLE_ENTITY,
        }
    }

    pub const fn code(self) -> &'static str {
        match self {
            Self::InvalidRequest => "invalid_request",
            Self::TerminalUnauthorized => "terminal_unauthorized",
            Self::TerminalForbidden => "terminal_forbidden",
            Self::RequestReplayed => "request_replayed",
            Self::IdempotencyKeyReused => "idempotency_key_reused",
            Self::PayloadTooLarge => "payload_too_large",
            Self::RateLimited => "rate_limited",
            Self::TemporarilyUnavailable => "temporarily_unavailable",
            Self::ConsentRequired => "consent_required",
        }
    }

    const fn title(self) -> &'static str {
        match self {
            Self::InvalidRequest => "The request is malformed",
            Self::TerminalUnauthorized => "The terminal is not recognised",
            Self::TerminalForbidden => "The terminal may not do this",
            Self::RequestReplayed => "The request was used before or is out of date",
            Self::IdempotencyKeyReused => "The idempotency key belongs to another request",
            Self::PayloadTooLarge => "The request body is too large",
            Self::RateLimited => "Too many requests",
            Self::TemporarilyUnavailable => "A dependency is unavailable",
            Self::ConsentRequired => "The customer's consent is required",
        }
    }
}

/// An RFC 9457 problem document. It never carries a stack trace, SQL or biometric value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Problem {
    #[serde(rename = "type")]
    pub kind_uri: String,
    pub title: String,
    pub status: u16,
    pub code: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry_after_seconds: Option<u64>,
}

/// An error answer: a kind plus the request it belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiError {
    kind: ApiErrorKind,
    request_id: Option<String>,
    retry_after_seconds: Option<u64>,
}

impl ApiError {
    pub fn new(kind: ApiErrorKind) -> Self {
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

    pub fn kind(&self) -> ApiErrorKind {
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

impl IntoResponse for ApiError {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_has_a_unique_code_and_a_matching_status() {
        let kinds = [
            ApiErrorKind::InvalidRequest,
            ApiErrorKind::TerminalUnauthorized,
            ApiErrorKind::TerminalForbidden,
            ApiErrorKind::RequestReplayed,
            ApiErrorKind::IdempotencyKeyReused,
            ApiErrorKind::PayloadTooLarge,
            ApiErrorKind::RateLimited,
            ApiErrorKind::TemporarilyUnavailable,
            ApiErrorKind::ConsentRequired,
        ];
        let codes: std::collections::HashSet<_> = kinds.iter().map(|kind| kind.code()).collect();

        assert_eq!(codes.len(), kinds.len());
        assert_eq!(ApiErrorKind::RequestReplayed.status(), StatusCode::CONFLICT);
        assert_eq!(ApiErrorKind::RateLimited.status().as_u16(), 429);
        assert_eq!(ApiErrorKind::ConsentRequired.status().as_u16(), 422);
    }

    #[test]
    fn a_problem_carries_the_request_id_and_retry_hint() {
        let problem = ApiError::new(ApiErrorKind::RateLimited)
            .for_request("r-1")
            .retry_after(7)
            .problem();

        assert_eq!(problem.status, 429);
        assert_eq!(problem.request_id.as_deref(), Some("r-1"));
        assert_eq!(problem.retry_after_seconds, Some(7));
        assert!(problem.kind_uri.ends_with("rate_limited"));
    }

    #[test]
    fn the_response_is_problem_json_with_retry_after() {
        let response = ApiError::new(ApiErrorKind::RateLimited)
            .retry_after(3)
            .into_response();

        assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(
            response.headers()[header::CONTENT_TYPE],
            "application/problem+json"
        );
        assert_eq!(response.headers()[header::RETRY_AFTER], "3");
    }
}
