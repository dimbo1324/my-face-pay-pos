use crate::api::EnrollmentResponseJson;
use crate::audit::AuditPublisher;
use crate::audit_outbox::AuditOutbox;
use crate::decision::DecisionLedger;
use crate::digest_key::DigestKey;
use crate::guard::RateLimiter;
use crate::guard::ReplayGuard;
use crate::idempotency::EnrollmentLedger;
use crate::metrics::GatewayMetrics;
use crate::problem::ApiError;
use crate::problem::ApiErrorKind;
use crate::problem::ProblemKind;
use crate::shared::AUDIT_REASON_RATE_LIMITED;
use crate::shared::AUDIT_REASON_TERMINAL_FORBIDDEN;
use crate::shared::DENY_REASON_FORBIDDEN;
use crate::shared::DENY_REASON_RATE_LIMITED;
use crate::shared::DENY_REASON_REPLAY;
use crate::shared::DENY_REASON_UNAUTHORIZED;
use crate::shared::HEADER_NONCE;
use crate::shared::HEADER_REQUEST_ID;
use crate::shared::HEADER_TIMESTAMP;
use crate::shared::NONCE_MAX_LEN;
use crate::shared::NONCE_MIN_LEN;
use crate::shared::audit_event_base;
use crate::shared::fingerprint_prefix;
use crate::shared::format_unix_rfc3339;
use crate::shared::header_str;
use axum::http::HeaderMap;
use facepay_messaging::Bus;
use facepay_messaging::DecisionStore;
use facepay_messaging::IdempotencyStore;
use facepay_platform::hex_lower;
use facepay_proto::facepay::audit::v1::AuditEvent;
use facepay_proto::facepay::audit::v1::EventKind;
use facepay_store::Directory;
use facepay_store::TerminalRecord;
use sha2::Digest;
use sha2::Sha256;
use std::sync::Arc;
use std::time::Instant;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use uuid::Uuid;

/// The client certificate fingerprint of the connection (SHA-256 of the DER, lower-case
/// hex). It is put in the request extensions by whatever terminates TLS; without it
/// every request is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientCertFingerprint(pub String);

impl ClientCertFingerprint {
    /// The fingerprint of a certificate given as DER bytes.
    pub fn from_certificate_der(der: &[u8]) -> Self {
        Self(hex_lower(&Sha256::digest(der)))
    }
}

/// The result of an enrollment request: the answer, and whether it is an earlier answer
/// repeated for the same idempotency key.
#[derive(Debug)]
pub(crate) struct EnrollmentOutcome {
    pub(crate) body: EnrollmentResponseJson,
    pub(crate) replayed: bool,
}

/// The request timeout when none is configured.
const DEFAULT_REQUEST_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(60);

/// Seconds since the Unix epoch; injectable so tests control the clock.
pub type Clock = Arc<dyn Fn() -> i64 + Send + Sync>;

/// The three headers that make a request unique and fresh.
pub(crate) struct RequestMeta {
    pub(crate) request_id: Uuid,
    nonce: String,
    timestamp: i64,
}

/// Where the terminal API keeps its state: the terminal directory, the store that makes
/// enrollment retries safe across gateway instances, and the store of identification
/// decisions that authorise payments.
pub struct GatewayStores {
    pub directory: Arc<dyn Directory>,
    pub idempotency: Arc<dyn IdempotencyStore>,
    /// Keys the body digest kept in `idempotency`, so the store alone cannot confirm a guess.
    /// There is no default; the caller supplies it.
    pub enrollment_digest_key: DigestKey,
    pub decisions: Arc<dyn DecisionStore>,
    /// Where audit events wait when the audit stream does not acknowledge them in time and the
    /// operation they record has already happened (enrollment, payment result).
    pub audit_outbox: Arc<AuditOutbox>,
}

impl std::fmt::Debug for GatewayStores {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter.write_str("GatewayStores")
    }
}

/// The buses of the terminal API. `general` carries the biometric, identity and audit calls.
/// `payments` carries sales and voids, on a bus of its own built with the request timeout
/// `payment_timeout`, because the adapter legitimately takes as long as the bank does; the
/// same timeout sets how long a retried payment may resume a spent decision. There is no
/// default: the general bus would cut a slow sale short and report it as `unknown`.
pub struct GatewayBuses {
    pub general: Bus,
    pub payments: Bus,
    pub payment_timeout: std::time::Duration,
}

impl std::fmt::Debug for GatewayBuses {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter
            .debug_struct("GatewayBuses")
            .field("payment_timeout", &self.payment_timeout)
            .finish_non_exhaustive()
    }
}

/// The terminal-facing logic: authenticate, guard, validate, call the services, audit.
pub struct GatewayService {
    pub(crate) directory: Arc<dyn Directory>,
    pub(crate) bus: Bus,
    pub(crate) payment_bus: Bus,
    replay: ReplayGuard,
    limiter: RateLimiter,
    pub(crate) clock: Clock,
    pub(crate) enrollments: EnrollmentLedger,
    pub(crate) decisions: DecisionLedger,
    audit: AuditPublisher,
    request_timeout: std::time::Duration,
    pub(crate) require_enrollment_consent: bool,
    pub(crate) metrics: GatewayMetrics,
    /// The rate table of the exchange-rate hint (D-48); `None` when the feature is off.
    pub(crate) exchange_rates: Option<Arc<crate::ExchangeRateBook>>,
}

impl std::fmt::Debug for GatewayService {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter.write_str("GatewayService")
    }
}

impl GatewayService {
    pub fn new(
        stores: GatewayStores,
        buses: GatewayBuses,
        replay: ReplayGuard,
        limiter: RateLimiter,
        clock: Clock,
    ) -> Self {
        Self {
            directory: stores.directory,
            payment_bus: buses.payments,
            audit: AuditPublisher::new(buses.general.clone(), stores.audit_outbox),
            bus: buses.general,
            replay,
            limiter,
            clock,
            enrollments: EnrollmentLedger::new(stores.idempotency, stores.enrollment_digest_key),
            decisions: DecisionLedger::new(stores.decisions, buses.payment_timeout),
            request_timeout: DEFAULT_REQUEST_TIMEOUT,
            require_enrollment_consent: false,
            metrics: GatewayMetrics::detached(),
            exchange_rates: None,
        }
    }

    /// Serves `GET /api/v1/exchange-rates` from `book`; `None` leaves the route out.
    #[must_use]
    pub fn with_exchange_rates(
        mut self,
        book: Option<Arc<crate::ExchangeRateBook>>,
    ) -> Self {
        self.exchange_rates = book;
        self
    }

    /// Records requests, outcomes and refusals into `metrics` (unexported by default).
    #[must_use]
    pub fn with_metrics(
        mut self,
        metrics: GatewayMetrics,
    ) -> Self {
        self.audit = self.audit.with_metrics(metrics.clone());
        self.metrics = metrics;
        self
    }

    /// Sets how long one terminal request may take in total, body read and handler together;
    /// the router answers 408 after that.
    #[must_use]
    pub fn with_request_timeout(
        mut self,
        request_timeout: std::time::Duration,
    ) -> Self {
        self.request_timeout = request_timeout;
        self
    }

    /// Refuses a terminal enrollment without the customer's consent (`consent_required`).
    #[must_use]
    pub fn with_enrollment_consent_required(
        mut self,
        required: bool,
    ) -> Self {
        self.require_enrollment_consent = required;
        self
    }

    pub(crate) fn request_timeout(&self) -> std::time::Duration {
        self.request_timeout
    }

    /// The outbox whose drain task the caller runs for the lifetime of the service.
    pub fn audit_outbox(&self) -> &Arc<AuditOutbox> {
        self.audit.outbox()
    }

    pub(crate) fn server_time(&self) -> String {
        format_unix_rfc3339((self.clock)()).unwrap_or_default()
    }

    /// Authenticates the terminal and applies the replay and rate guards. A refusal here is
    /// also audited as `ACCESS_DENIED` when the terminal is known.
    pub(crate) async fn admit(
        &self,
        fingerprint: Option<&ClientCertFingerprint>,
        headers: &HeaderMap,
        needs_enroll: bool,
    ) -> Result<(TerminalRecord, RequestMeta), ApiError> {
        let unauthorized = || ApiError::new(ApiErrorKind::TerminalUnauthorized);
        let fingerprint = fingerprint.ok_or_else(|| {
            tracing::warn!(
                reason = DENY_REASON_UNAUTHORIZED,
                "terminal request missing client certificate"
            );
            self.metrics.admission_refused(DENY_REASON_UNAUTHORIZED);

            unauthorized()
        })?;
        let terminal = self
            .directory
            .terminal_by_fingerprint(&fingerprint.0)
            .await
            .map_err(|error| {
                tracing::error!(%error, "terminal lookup failed");

                ApiError::new(ApiErrorKind::TemporarilyUnavailable)
            })?
            .ok_or_else(|| {
                tracing::warn!(
                    fingerprint = fingerprint_prefix(&fingerprint.0),
                    reason = DENY_REASON_UNAUTHORIZED,
                    "unknown terminal certificate refused"
                );
                self.metrics.admission_refused(DENY_REASON_UNAUTHORIZED);

                unauthorized()
            })?;
        let meta = Self::meta(headers)?;
        let request_id = meta.request_id.to_string();
        let denied = |kind: ApiErrorKind| ApiError::new(kind).for_request(&request_id);

        if needs_enroll && !terminal.can_enroll {
            tracing::warn!(
                request_id = %request_id,
                terminal_id = %terminal.id,
                tenant_id = %terminal.tenant_id,
                reason = DENY_REASON_FORBIDDEN,
                "terminal lacks enroll permission"
            );
            self.metrics.admission_refused(DENY_REASON_FORBIDDEN);
            self.deny(&terminal, &request_id, AUDIT_REASON_TERMINAL_FORBIDDEN)
                .await;

            return Err(denied(ApiErrorKind::TerminalForbidden));
        }

        if let Err(kind) = self
            .replay
            .check(terminal.id, &meta.nonce, meta.timestamp, (self.clock)())
            .await
        {
            tracing::warn!(
                request_id = %request_id,
                terminal_id = %terminal.id,
                tenant_id = %terminal.tenant_id,
                reason = DENY_REASON_REPLAY,
                "terminal request failed replay check"
            );
            self.metrics.admission_refused(DENY_REASON_REPLAY);
            self.deny(&terminal, &request_id, &kind.code().to_uppercase())
                .await;

            return Err(denied(kind));
        }

        if let Err(wait) = self.limiter.check(terminal.id, Instant::now()) {
            tracing::warn!(
                request_id = %request_id,
                terminal_id = %terminal.id,
                tenant_id = %terminal.tenant_id,
                reason = DENY_REASON_RATE_LIMITED,
                retry_after_seconds = wait,
                "terminal rate limit exceeded"
            );
            self.metrics.admission_refused(DENY_REASON_RATE_LIMITED);
            self.deny(&terminal, &request_id, AUDIT_REASON_RATE_LIMITED)
                .await;

            return Err(denied(ApiErrorKind::RateLimited).retry_after(wait));
        }

        Ok((terminal, meta))
    }

    pub(crate) fn meta(headers: &HeaderMap) -> Result<RequestMeta, ApiError> {
        let invalid = || ApiError::new(ApiErrorKind::InvalidRequest);
        let request_id = header_str(headers, HEADER_REQUEST_ID)
            .and_then(|v| Uuid::parse_str(v).ok())
            .ok_or_else(invalid)?;
        let nonce = header_str(headers, HEADER_NONCE)
            .filter(|nonce| {
                (NONCE_MIN_LEN..=NONCE_MAX_LEN).contains(&nonce.len())
                    && nonce
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            })
            .ok_or_else(|| invalid().for_request(&request_id.to_string()))?;
        let timestamp = header_str(headers, HEADER_TIMESTAMP)
            .and_then(|v| OffsetDateTime::parse(v, &Rfc3339).ok())
            .map(OffsetDateTime::unix_timestamp)
            .ok_or_else(|| invalid().for_request(&request_id.to_string()))?;

        Ok(RequestMeta {
            request_id,
            nonce: nonce.to_owned(),
            timestamp,
        })
    }

    pub(crate) fn audit(
        &self,
        terminal: &TerminalRecord,
        request_id: &str,
        kind: EventKind,
    ) -> AuditEvent {
        audit_event_base(
            request_id,
            kind,
            (self.clock)(),
            Some(terminal.tenant_id),
            Some(terminal.id),
        )
    }

    /// For events whose operation must not go ahead, or be reported as done, without a trace:
    /// an unacknowledged event becomes `temporarily_unavailable`.
    pub(crate) async fn audit_required(
        &self,
        event: AuditEvent,
        started: Instant,
    ) -> Result<(), ApiErrorKind> {
        self.audit_required_stage(event, started, None).await
    }

    pub(crate) async fn audit_required_stage(
        &self,
        event: AuditEvent,
        started: Instant,
        stage: Option<&str>,
    ) -> Result<(), ApiErrorKind> {
        self.audit
            .required(event, started, stage)
            .await
            .map_err(|_| ApiErrorKind::TemporarilyUnavailable)
    }

    /// For events written after something irrevocable has already happened (an enrollment, a
    /// payment answer): see [`AuditPublisher::durable`].
    pub(crate) async fn audit_durable(
        &self,
        event: AuditEvent,
        started: Instant,
        stage: Option<&str>,
    ) {
        self.audit.durable(event, started, stage).await;
    }

    /// For refusals (`ACCESS_DENIED`): see [`AuditPublisher::best_effort`].
    pub(crate) async fn audit_best_effort(
        &self,
        event: AuditEvent,
        started: Instant,
        stage: Option<&str>,
    ) {
        self.audit.best_effort(event, started, stage).await;
    }

    pub(crate) async fn deny(
        &self,
        terminal: &TerminalRecord,
        request_id: &str,
        reason: &str,
    ) {
        let mut event = self.audit(terminal, request_id, EventKind::AccessDenied);

        event.reason = reason.to_owned();

        self.audit_best_effort(event, Instant::now(), None).await;
    }
}
