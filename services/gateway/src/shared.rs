//! Shared wire constants, header helpers, audit builders and payment status mappings used
//! across the terminal, bank and admin surfaces of the gateway.

use crate::SERVICE;
use crate::api::CONSENT_SKEW_SECONDS;
use crate::api::MAX_CONSENT_VERSION;
use crate::api::is_token_byte;
use axum::http::HeaderMap;
use axum::http::HeaderValue;
use axum::http::header;
use axum::response::Response;
use facepay_proto::facepay::audit::v1::AuditEvent;
use facepay_proto::facepay::audit::v1::EventKind;
use facepay_proto::facepay::common::v1::Envelope;
use facepay_proto::facepay::payments::v1::DeclineReason;
use facepay_proto::facepay::payments::v1::PaymentStatus;
use facepay_proto::facepay::payments::v1::VoidResult;
use std::time::Duration;
use std::time::Instant;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use uuid::Uuid;

pub(crate) const HEADER_REQUEST_ID: &str = "x-request-id";
pub(crate) const HEADER_NONCE: &str = "x-nonce";
pub(crate) const HEADER_TIMESTAMP: &str = "x-timestamp";
pub(crate) const HEADER_IDEMPOTENCY_KEY: &str = "idempotency-key";
pub(crate) const HEADER_IDEMPOTENT_REPLAYED: &str = "idempotent-replayed";
pub(crate) const HEADER_API_KEY: &str = "x-api-key";
pub(crate) const HEADER_OPERATOR_ID: &str = "x-operator-id";
pub(crate) const HEADER_VALUE_TRUE: &str = "true";
pub(crate) const CACHE_CONTROL_NO_STORE: &str = "no-store";
pub(crate) const CONTENT_TYPE_PROBLEM_JSON: &str = "application/problem+json";
pub(crate) const PROBLEM_URI_PREFIX: &str = "urn:facepay:problem:";

pub(crate) const RATE_LIMIT_WINDOW: Duration = Duration::from_secs(60);
pub(crate) const NONCE_MIN_LEN: usize = 22;
pub(crate) const NONCE_MAX_LEN: usize = 64;
pub(crate) const FINGERPRINT_AUDIT_PREFIX_LEN: usize = 12;
pub(crate) const ALPN_HTTP_1_1: &[u8] = b"http/1.1";

pub(crate) const ROUTE_IDENTIFICATIONS: &str = "/api/v1/identifications";
pub(crate) const ROUTE_ENROLLMENTS: &str = "/api/v1/enrollments";
pub(crate) const ROUTE_PAYMENTS: &str = "/api/v1/payments";
pub(crate) const ROUTE_PAYMENT_VOID: &str = "/api/v1/payments/{payment_id}/void";
pub(crate) const ROUTE_USER_ERASE: &str = "/api/v1/users/{user_id}";
pub(crate) const ROUTE_HEALTH: &str = "/api/v1/health";
pub(crate) const ROUTE_PAYMENTS_PREFIX: &str = "/api/v1/payments/";
pub(crate) const ROUTE_VOID_SUFFIX: &str = "/void";
pub(crate) const ROUTE_USERS_PREFIX: &str = "/api/v1/users/";

pub(crate) const ROUTE_BANK_ENROLLMENTS: &str = "/bank/v1/enrollments";
pub(crate) const ROUTE_BANK_ENROLLMENT_ONE: &str = "/bank/v1/enrollments/{customer_ref}";
#[cfg(feature = "demo")]
pub(crate) const ROUTE_BANK_DEMO: &str = "/demo/bank";

pub(crate) const ROUTE_ADMIN_TERMINALS: &str = "/admin/v1/tenants/{tenant_id}/terminals";
pub(crate) const ROUTE_ADMIN_TERMINAL_ONE: &str =
    "/admin/v1/tenants/{tenant_id}/terminals/{terminal_id}";
pub(crate) const ROUTE_ADMIN_TERMINAL_BLOCK: &str =
    "/admin/v1/tenants/{tenant_id}/terminals/{terminal_id}/block";
pub(crate) const ROUTE_ADMIN_TERMINAL_UNBLOCK: &str =
    "/admin/v1/tenants/{tenant_id}/terminals/{terminal_id}/unblock";
pub(crate) const ROUTE_ADMIN_TERMINAL_REVOKE: &str =
    "/admin/v1/tenants/{tenant_id}/terminals/{terminal_id}/revoke";
pub(crate) const ROUTE_ADMIN_USER_ONE: &str = "/admin/v1/tenants/{tenant_id}/users/{user_id}";
pub(crate) const ROUTE_ADMIN_USER_ERASE: &str =
    "/admin/v1/tenants/{tenant_id}/users/{user_id}/erase";
pub(crate) const ROUTE_ADMIN_PAYMENT_ONE: &str =
    "/admin/v1/tenants/{tenant_id}/payments/{payment_id}";
pub(crate) const ROUTE_ADMIN_PAYMENT_VOID: &str =
    "/admin/v1/tenants/{tenant_id}/payments/{payment_id}/void";

pub(crate) const ENCODING_RGB24: &str = "rgb24";
pub(crate) const ENCODING_JPEG: &str = "jpeg";
pub(crate) const ENCODING_PNG: &str = "png";

pub(crate) const VERDICT_LIVE: &str = "live";
pub(crate) const VERDICT_SPOOF: &str = "spoof";
pub(crate) const VERDICT_UNCERTAIN: &str = "uncertain";

pub(crate) const DECISION_MATCHED: &str = "matched";
pub(crate) const DECISION_NOT_FOUND: &str = "not_found";
pub(crate) const DECISION_AMBIGUOUS: &str = "ambiguous";
pub(crate) const DECISION_LIVENESS_FAILED: &str = "liveness_failed";
pub(crate) const DECISION_QUALITY_REJECTED: &str = "quality_rejected";
pub(crate) const DECISION_MODEL_INCOMPATIBLE: &str = "model_incompatible";

pub(crate) const PAYMENT_STATUS_APPROVED: &str = "approved";
pub(crate) const PAYMENT_STATUS_DECLINED: &str = "declined";
pub(crate) const PAYMENT_STATUS_UNKNOWN: &str = "unknown";
pub(crate) const PAYMENT_STATUS_VOIDED: &str = "voided";
pub(crate) const PAYMENT_STATUS_VOID_UNKNOWN: &str = "void_unknown";
pub(crate) const PAYMENT_STATUS_VOID_FAILED: &str = "void_failed";

pub(crate) const DECLINE_INSUFFICIENT_FUNDS: &str = "insufficient_funds";
pub(crate) const DECLINE_NOT_PERMITTED: &str = "not_permitted";
pub(crate) const DECLINE_LIMIT_EXCEEDED: &str = "limit_exceeded";
pub(crate) const DECLINE_PROCESSOR_UNAVAILABLE: &str = "processor_unavailable";
pub(crate) const DECLINE_INVALID_REQUEST: &str = "invalid_request";
pub(crate) const DECLINE_IDEMPOTENCY_CONFLICT: &str = "idempotency_conflict";
pub(crate) const DECLINE_DECISION_INVALID: &str = "decision_invalid";

pub(crate) const DENY_REASON_UNAUTHORIZED: &str = "unauthorized";
pub(crate) const DENY_REASON_FORBIDDEN: &str = "forbidden";
pub(crate) const DENY_REASON_REPLAY: &str = "replay";
pub(crate) const DENY_REASON_RATE_LIMITED: &str = "rate_limited";

pub(crate) const AUDIT_REASON_TERMINAL_FORBIDDEN: &str = "TERMINAL_FORBIDDEN";
pub(crate) const AUDIT_REASON_RATE_LIMITED: &str = "RATE_LIMITED";
pub(crate) const AUDIT_REASON_USER_NOT_CREATED_BY_TERMINAL: &str = "USER_NOT_CREATED_BY_TERMINAL";
pub(crate) const AUDIT_REASON_PAYER_NOT_ACTIVE: &str = "PAYER_NOT_ACTIVE";

pub(crate) const ADMIN_STEP_REQUESTED: &str = "REQUESTED";
pub(crate) const ADMIN_STEP_DONE: &str = "DONE";
pub(crate) const ADMIN_STEP_FAILED_NOT_FOUND: &str = "FAILED_NOT_FOUND";
pub(crate) const ADMIN_STEP_FAILED_TEMPORARILY_UNAVAILABLE: &str = "FAILED_TEMPORARILY_UNAVAILABLE";
pub(crate) const ADMIN_STEP_FAILED_VOID_FAILED: &str = "FAILED_VOID_FAILED";
pub(crate) const ADMIN_STEP_FAILED_UNKNOWN: &str = "FAILED_UNKNOWN";

pub(crate) const HEALTH_STATUS_UP: &str = "up";

/// Reads a single UTF-8 header value by name.
pub(crate) fn header_str<'a>(
    headers: &'a HeaderMap,
    name: &str,
) -> Option<&'a str> {
    headers.get(name)?.to_str().ok()
}

/// Stamps `X-Request-Id` and `Cache-Control: no-store` on a response.
pub(crate) fn stamp_response(
    request_id: Uuid,
    mut response: Response,
) -> Response {
    let headers = response.headers_mut();

    if let Ok(value) = HeaderValue::from_str(&request_id.to_string()) {
        headers.insert(HEADER_REQUEST_ID, value);
    }

    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static(CACHE_CONTROL_NO_STORE),
    );

    response
}

/// Formats a Unix timestamp (seconds) as UTC RFC 3339, or `None` when out of range.
pub(crate) fn format_unix_rfc3339(unix_seconds: i64) -> Option<String> {
    OffsetDateTime::from_unix_timestamp(unix_seconds)
        .ok()
        .and_then(|moment| moment.format(&Rfc3339).ok())
}

/// Validates consent version token and RFC 3339 timestamp within allowed future skew, returning
/// the parsed Unix timestamp in seconds.
pub(crate) fn validate_consent(
    version: &str,
    granted_at: &str,
    now_unix: i64,
) -> Option<i64> {
    if version.is_empty()
        || version.len() > MAX_CONSENT_VERSION
        || !version.bytes().all(is_token_byte)
    {
        return None;
    }

    let granted_at_unix = OffsetDateTime::parse(granted_at, &Rfc3339)
        .ok()?
        .unix_timestamp();

    (granted_at_unix <= now_unix.saturating_add(CONSENT_SKEW_SECONDS)).then_some(granted_at_unix)
}

/// Builds the common envelope, kind, timestamp and optional tenant/terminal fields of an audit
/// event.
pub(crate) fn audit_event_base(
    request_id: &str,
    kind: EventKind,
    occurred_at_unix: i64,
    tenant_id: Option<Uuid>,
    terminal_id: Option<Uuid>,
) -> AuditEvent {
    AuditEvent {
        envelope: Some(Envelope::new(request_id, SERVICE)),
        kind: kind as i32,
        occurred_at: Some(facepay_proto::Timestamp {
            seconds: occurred_at_unix,
            nanos: 0,
        }),
        tenant_id: tenant_id.map(|id| id.to_string()).unwrap_or_default(),
        terminal_id: terminal_id.map(|id| id.to_string()).unwrap_or_default(),
        ..AuditEvent::default()
    }
}

/// Wire name of a protobuf [`PaymentStatus`].
pub(crate) fn payment_status_name(status: i32) -> &'static str {
    match PaymentStatus::try_from(status) {
        Ok(PaymentStatus::Approved) => PAYMENT_STATUS_APPROVED,
        Ok(PaymentStatus::Declined) => PAYMENT_STATUS_DECLINED,
        Ok(PaymentStatus::Voided) => PAYMENT_STATUS_VOIDED,
        Ok(PaymentStatus::VoidUnknown) => PAYMENT_STATUS_VOID_UNKNOWN,
        Ok(PaymentStatus::Unknown | PaymentStatus::Unspecified) | Err(_) => PAYMENT_STATUS_UNKNOWN,
    }
}

/// Wire name of a protobuf [`DeclineReason`], or `None` when unspecified/unknown.
pub(crate) fn decline_reason_name(reason: i32) -> Option<&'static str> {
    match DeclineReason::try_from(reason) {
        Ok(DeclineReason::InsufficientFunds) => Some(DECLINE_INSUFFICIENT_FUNDS),
        Ok(DeclineReason::NotPermitted) => Some(DECLINE_NOT_PERMITTED),
        Ok(DeclineReason::LimitExceeded) => Some(DECLINE_LIMIT_EXCEEDED),
        Ok(DeclineReason::ProcessorUnavailable) => Some(DECLINE_PROCESSOR_UNAVAILABLE),
        Ok(DeclineReason::InvalidRequest) => Some(DECLINE_INVALID_REQUEST),
        Ok(DeclineReason::IdempotencyConflict) => Some(DECLINE_IDEMPOTENCY_CONFLICT),
        Ok(DeclineReason::Unspecified) | Err(_) => None,
    }
}

/// Terminal-facing decline reason: any reason outside the terminal contract becomes
/// `not_permitted` (still a decline, never an approval).
pub(crate) fn terminal_decline_reason(reason: i32) -> &'static str {
    match DeclineReason::try_from(reason) {
        Ok(DeclineReason::InsufficientFunds) => DECLINE_INSUFFICIENT_FUNDS,
        Ok(DeclineReason::LimitExceeded) => DECLINE_LIMIT_EXCEEDED,
        Ok(DeclineReason::ProcessorUnavailable) => DECLINE_PROCESSOR_UNAVAILABLE,
        _ => DECLINE_NOT_PERMITTED,
    }
}

/// Wire name of a protobuf [`VoidResult`].
pub(crate) fn void_result_name(result: i32) -> &'static str {
    match VoidResult::try_from(result) {
        Ok(VoidResult::Voided) => PAYMENT_STATUS_VOIDED,
        Ok(VoidResult::VoidFailed) => PAYMENT_STATUS_VOID_FAILED,
        Ok(VoidResult::Unknown | VoidResult::Unspecified) | Err(_) => PAYMENT_STATUS_UNKNOWN,
    }
}

/// Safe prefix of a certificate fingerprint for audit trails and logs.
pub(crate) fn fingerprint_prefix(fingerprint: &str) -> &str {
    let end = fingerprint
        .char_indices()
        .nth(FINGERPRINT_AUDIT_PREFIX_LEN)
        .map_or(fingerprint.len(), |(index, _)| index);

    &fingerprint[..end]
}

/// Whole milliseconds elapsed since `started`, clamped to `u64::MAX`.
pub(crate) fn elapsed_ms(started: Instant) -> u64 {
    u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)
}
