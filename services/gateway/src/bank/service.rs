use crate::SERVICE;
use crate::audit::AuditPublisher;
use crate::audit_outbox::AuditOutbox;
use crate::bank::auth::ApiKeyAuth;
use crate::bank::auth::Failure;
use crate::bank::auth::FailureThrottle;
use crate::bank::error::BankError;
use crate::bank::error::BankErrorKind;
use crate::bank::json::EnrolledJson;
use crate::bank::json::EnrollmentStatusJson;
use crate::bank::json::valid_customer_ref;
use crate::digest_key::DigestKey;
use crate::guard::RateLimiter;
use crate::idempotency::EnrollmentLedger;
use crate::operator_id::OperatorId;
use crate::problem::ProblemKind;
use crate::service::Clock;
use crate::shared::HEADER_API_KEY;
use crate::shared::HEADER_OPERATOR_ID;
use crate::shared::audit_event_base;
use crate::shared::elapsed_ms;
use crate::shared::header_str;
use axum::http::HeaderMap;
use facepay_messaging::Bus;
use facepay_messaging::IdempotencyStore;
use facepay_proto::Subject;
use facepay_proto::facepay::audit::v1::AuditEvent;
use facepay_proto::facepay::audit::v1::EventKind;
use facepay_proto::facepay::common::v1::Envelope;
use facepay_proto::facepay::common::v1::Outcome;
use facepay_proto::facepay::identity::v1::EraseRequest;
use facepay_proto::facepay::identity::v1::EraseResponse;
use facepay_store::CustomerRecord;
use facepay_store::CustomerRegistry;
use std::net::IpAddr;
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::OwnedSemaphorePermit;
use tokio::sync::Semaphore;
use uuid::Uuid;

/// Who may call the bank channel and how often.
#[derive(Debug)]
pub struct BankAccess {
    auth: ApiKeyAuth,
    limiter: RateLimiter,
    throttle: FailureThrottle,
}

impl BankAccess {
    /// `limiter` counts the partner's valid requests; `throttle` locks a peer out after too
    /// many wrong keys, before the key is even compared.
    pub fn new(
        auth: ApiKeyAuth,
        limiter: RateLimiter,
        throttle: FailureThrottle,
    ) -> Self {
        Self {
            auth,
            limiter,
            throttle,
        }
    }
}

/// Where the bank channel keeps its state.
pub struct BankStores {
    pub registry: Arc<dyn CustomerRegistry>,
    pub idempotency: Arc<dyn IdempotencyStore>,
    /// Keys the request digest kept in `idempotency`, so the store alone cannot confirm a
    /// guessed photo. There is no default; the caller supplies it.
    pub digest_key: DigestKey,
    /// The gateway's audit outbox, shared with the terminal API: bank-channel results the
    /// audit stream does not acknowledge wait there.
    pub audit_outbox: Arc<AuditOutbox>,
}

impl std::fmt::Debug for BankStores {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter.write_str("BankStores")
    }
}

/// Deployment settings of the bank channel.
#[derive(Debug, Clone, Copy)]
pub struct BankSettings {
    /// The tenant every bank customer belongs to.
    pub tenant_id: Uuid,
    pub max_photo_bytes: usize,
    /// Requests handled at the same time; more are refused with `rate_limited`.
    pub max_concurrent_requests: usize,
    /// Total time one request may take, body read and handler together; after it the router
    /// answers 408.
    pub request_timeout: std::time::Duration,
}

/// The result of an enrollment: the pseudonymous user id, and whether it is an earlier
/// answer repeated for the same idempotency key.
#[derive(Debug)]
pub(crate) struct Enrolled {
    pub(crate) body: EnrolledJson,
    pub(crate) replayed: bool,
}

/// The bank-facing logic: authenticate the partner, validate, call the worker and identity
/// service over NATS, link the customer reference, audit. Photos pass through memory only.
pub struct BankService {
    pub(super) settings: BankSettings,
    access: BankAccess,
    pub(super) registry: Arc<dyn CustomerRegistry>,
    pub(super) enrollments: EnrollmentLedger,
    pub(super) digest_key: DigestKey,
    pub(super) bus: Bus,
    pub(super) audit: AuditPublisher,
    pub(super) clock: Clock,
    permits: Arc<Semaphore>,
    require_operator_id: bool,
}

impl std::fmt::Debug for BankService {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter.write_str("BankService")
    }
}

impl BankService {
    pub fn new(
        settings: BankSettings,
        access: BankAccess,
        stores: BankStores,
        bus: Bus,
        clock: Clock,
    ) -> Self {
        Self {
            permits: Arc::new(Semaphore::new(settings.max_concurrent_requests.max(1))),
            settings,
            access,
            registry: stores.registry,
            enrollments: EnrollmentLedger::new(stores.idempotency, stores.digest_key.clone()),
            digest_key: stores.digest_key,
            audit: AuditPublisher::new(bus.clone(), stores.audit_outbox),
            bus,
            clock,
            require_operator_id: false,
        }
    }

    /// Makes `X-Operator-Id` mandatory on enrollments and erasures (`bank.require_operator_id`).
    /// Without it the header is optional, which keeps bank-v1 compatible; a malformed one is
    /// always refused.
    #[must_use]
    pub fn with_required_operator_id(
        mut self,
        required: bool,
    ) -> Self {
        self.require_operator_id = required;

        self
    }

    /// The bank operator the bank names in `X-Operator-Id`: the bank's own claim, attested only
    /// by the partner API key that admitted the request, never verified by the platform.
    /// `Ok(None)` when the header is absent and not required.
    pub(super) fn operator(
        &self,
        headers: &HeaderMap,
    ) -> Result<Option<OperatorId>, BankErrorKind> {
        let mut values = headers.get_all(HEADER_OPERATOR_ID).iter();

        match (values.next(), values.next()) {
            (None, _) if self.require_operator_id => Err(BankErrorKind::InvalidRequest),
            (None, _) => Ok(None),
            (Some(value), None) => value
                .to_str()
                .ok()
                .and_then(OperatorId::parse)
                .map(Some)
                .ok_or(BankErrorKind::InvalidRequest),
            (Some(_), Some(_)) => Err(BankErrorKind::InvalidRequest),
        }
    }

    pub(crate) fn max_photo_bytes(&self) -> usize {
        self.settings.max_photo_bytes
    }

    pub(crate) fn request_timeout(&self) -> std::time::Duration {
        self.settings.request_timeout
    }

    /// Takes one of the concurrent-request slots, or refuses at once.
    pub(crate) fn acquire(
        &self,
        request_id: &str,
    ) -> Result<OwnedSemaphorePermit, BankError> {
        Arc::clone(&self.permits).try_acquire_owned().map_err(|_| {
            tracing::warn!(
                request_id = %request_id,
                tenant_id = %self.settings.tenant_id,
                "bank channel is busy; request refused"
            );

            BankError::new(BankErrorKind::RateLimited)
                .for_request(request_id)
                .retry_after(1)
        })
    }

    /// Checks the API key and the rate limit; the router calls it once per request, before
    /// the body is read. A peer that used up its failure budget is refused BEFORE its key is
    /// compared. Refused keys are audited while the budget lasts and counted afterwards.
    #[tracing::instrument(skip_all, fields(request_id = %request_id, tenant_id = %self.settings.tenant_id))]
    pub(crate) async fn admit(
        &self,
        request_id: Uuid,
        headers: &HeaderMap,
        peer: Option<IpAddr>,
    ) -> Result<(), BankError> {
        let id = request_id.to_string();
        let now = Instant::now();

        if let Some(wait) = self.access.throttle.locked_for(peer, now) {
            let refused = self.access.throttle.note_refused();

            if refused.is_power_of_two() {
                tracing::warn!(refused, "peer is locked out after wrong API keys");
            }

            return Err(BankError::new(BankErrorKind::RateLimited)
                .for_request(&id)
                .retry_after(wait));
        }

        if !self
            .access
            .auth
            .accepts(header_str(headers, HEADER_API_KEY).unwrap_or_default())
        {
            tracing::warn!(request_id = %id, tenant_id = %self.settings.tenant_id, "bank API key refused");

            let reason = match self.access.throttle.record_failure(peer, now) {
                Failure::Counted => "BANK_API_KEY_INVALID",
                Failure::LockoutStarted => "BANK_API_KEY_LOCKOUT",
            };

            self.deny(&id, reason).await;

            return Err(BankError::new(BankErrorKind::ApiKeyInvalid).for_request(&id));
        }

        if let Err(wait) = self
            .access
            .limiter
            .check(self.settings.tenant_id, Instant::now())
        {
            tracing::warn!(
                request_id = %id,
                tenant_id = %self.settings.tenant_id,
                retry_after_seconds = wait,
                "bank rate limit reached"
            );
            self.deny(&id, "BANK_RATE_LIMITED").await;

            return Err(BankError::new(BankErrorKind::RateLimited)
                .for_request(&id)
                .retry_after(wait));
        }

        Ok(())
    }

    /// Enrolls the customer from a photo. The caller has already admitted the request.
    #[tracing::instrument(skip_all, fields(request_id = %request_id, tenant_id = %self.settings.tenant_id))]
    pub(crate) async fn enroll(
        &self,
        request_id: Uuid,
        headers: &HeaderMap,
        body: &[u8],
    ) -> Result<Enrolled, BankError> {
        let started = Instant::now();
        let id = request_id.to_string();
        let operator = self.operator(headers);
        let attributed = operator.as_ref().ok().and_then(Option::as_ref);
        let result = match &operator {
            Ok(_) => self.enroll_admitted(&id, headers, attributed, body).await,
            Err(kind) => Err(BankError::new(*kind).for_request(&id)),
        };
        let mut event = self.event(&id, EventKind::Enrollment, "BANK_ENROLLMENT");

        match &result {
            Ok(done) if done.replayed => {
                tracing::info!(
                    request_id = %id,
                    tenant_id = %self.settings.tenant_id,
                    action = "bank_enroll",
                    outcome = "replayed",
                    elapsed_ms = elapsed_ms(started),
                    "bank enrollment replayed"
                );
            }
            Ok(done) => {
                event.user_id.clone_from(&done.body.user_id);
                self.publish(event, started, attributed).await;

                tracing::info!(
                    request_id = %id,
                    tenant_id = %self.settings.tenant_id,
                    user_id = %done.body.user_id,
                    action = "bank_enroll",
                    outcome = "enrolled",
                    elapsed_ms = elapsed_ms(started),
                    "bank customer enrolled"
                );
            }
            Err(error) => {
                let kind = error.kind();

                event.reason = format!("BANK_ENROLLMENT_{}", kind.code().to_uppercase());
                event.decision = Self::decision_of(kind) as i32;
                self.publish(event, started, attributed).await;

                tracing::warn!(
                    request_id = %id,
                    tenant_id = %self.settings.tenant_id,
                    action = "bank_enroll",
                    outcome = kind.code(),
                    elapsed_ms = elapsed_ms(started),
                    "bank enrollment rejected"
                );
            }
        }

        result
    }

    /// The enrollment of one customer reference.
    #[tracing::instrument(skip_all, fields(request_id = %request_id, tenant_id = %self.settings.tenant_id))]
    pub(crate) async fn status(
        &self,
        request_id: Uuid,
        customer_ref: &str,
    ) -> Result<EnrollmentStatusJson, BankError> {
        let started = Instant::now();
        let id = request_id.to_string();
        let fail = |kind: BankErrorKind| BankError::new(kind).for_request(&id);
        let record = self
            .lookup(customer_ref)
            .await
            .map_err(fail)?
            .filter(|record| !record.user_erased)
            .ok_or_else(|| {
                tracing::warn!(
                    request_id = %id,
                    tenant_id = %self.settings.tenant_id,
                    action = "bank_status",
                    outcome = "not_found",
                    elapsed_ms = elapsed_ms(started),
                    "bank enrollment status not found"
                );

                fail(BankErrorKind::EnrollmentNotFound)
            })?;
        let view = EnrollmentStatusJson::new(customer_ref, &record).map_err(fail)?;

        tracing::info!(
            request_id = %id,
            tenant_id = %self.settings.tenant_id,
            action = "bank_status",
            outcome = "enrolled",
            elapsed_ms = elapsed_ms(started),
            "bank enrollment status served"
        );

        Ok(view)
    }

    /// Erases every template of the customer and removes the link; the customer can be
    /// enrolled again later. The link is found whatever the state of its user, and the erase
    /// is idempotent, so a call that failed half way can simply be repeated.
    #[tracing::instrument(skip_all, fields(request_id = %request_id, tenant_id = %self.settings.tenant_id))]
    pub(crate) async fn erase(
        &self,
        request_id: Uuid,
        headers: &HeaderMap,
        customer_ref: &str,
    ) -> Result<(), BankError> {
        let started = Instant::now();
        let id = request_id.to_string();
        let fail = |kind: BankErrorKind| BankError::new(kind).for_request(&id);
        let operator = match self.operator(headers) {
            Ok(operator) => operator,
            Err(kind) => {
                self.deny(&id, "BANK_OPERATOR_INVALID").await;
                self.log_failure(&id, "bank_erase", kind.code(), started);

                return Err(fail(kind));
            }
        };
        let operator = operator.as_ref();
        let record = self
            .lookup(customer_ref)
            .await
            .map_err(fail)?
            .ok_or_else(|| {
                self.log_failure(&id, "bank_erase", "not_found", started);

                fail(BankErrorKind::EnrollmentNotFound)
            })?;
        let event_for = |reason: &str| {
            let mut event = self.event(&id, EventKind::Erasure, reason);

            event.user_id = record.user_id.to_string();

            event
        };
        let mut intent = event_for("BANK_ERASURE_REQUESTED");

        Self::attribute(&mut intent, operator);

        if self
            .audit
            .required(intent, started, Some("requested"))
            .await
            .is_err()
        {
            return Err(fail(BankErrorKind::TemporarilyUnavailable));
        }

        if let Err(kind) = self.erase_user(&id, record.user_id).await {
            self.publish(event_for("BANK_ERASURE_FAILED"), started, operator)
                .await;
            self.log_failure(&id, "bank_erase", kind.code(), started);

            return Err(fail(kind));
        }

        if let Err(error) = self
            .registry
            .unbind(self.settings.tenant_id, customer_ref)
            .await
        {
            tracing::error!(%error, user_id = %record.user_id, "customer link could not be removed");
            self.publish(event_for("BANK_ERASURE_UNLINK_FAILED"), started, operator)
                .await;

            return Err(fail(BankErrorKind::TemporarilyUnavailable));
        }

        self.log_outcome(&id, "bank_erase", "erased", started);
        self.publish(event_for("BANK_ERASURE"), started, operator)
            .await;

        Ok(())
    }

    /// The link of a customer reference, whatever the state of its user.
    pub(super) async fn lookup(
        &self,
        customer_ref: &str,
    ) -> Result<Option<CustomerRecord>, BankErrorKind> {
        if !valid_customer_ref(customer_ref) {
            return Err(BankErrorKind::InvalidRequest);
        }

        self.registry
            .customer(self.settings.tenant_id, customer_ref)
            .await
            .map_err(|error| {
                tracing::error!(%error, "customer lookup failed");

                BankErrorKind::TemporarilyUnavailable
            })
    }

    pub(super) async fn erase_user(
        &self,
        request_id: &str,
        user_id: Uuid,
    ) -> Result<(), BankErrorKind> {
        let answer: EraseResponse = self
            .bus
            .call(
                &Subject::ERASE,
                &EraseRequest {
                    envelope: Some(Envelope::new(request_id, SERVICE)),
                    tenant_id: self.settings.tenant_id.to_string(),
                    user_id: user_id.to_string(),
                },
            )
            .await
            .map_err(|error| {
                tracing::error!(%error, "identity-service unreachable");

                BankErrorKind::TemporarilyUnavailable
            })?;

        if answer.outcome == Outcome::Ok as i32 {
            Ok(())
        } else {
            Err(BankErrorKind::TemporarilyUnavailable)
        }
    }

    pub(super) fn event(
        &self,
        request_id: &str,
        kind: EventKind,
        reason: &str,
    ) -> AuditEvent {
        let mut event = audit_event_base(
            request_id,
            kind,
            (self.clock)(),
            Some(self.settings.tenant_id),
            None,
        );

        reason.clone_into(&mut event.reason);
        event
    }

    fn log_outcome(
        &self,
        request_id: &str,
        action: &str,
        outcome: &str,
        started: Instant,
    ) {
        tracing::info!(
            request_id = %request_id,
            tenant_id = %self.settings.tenant_id,
            action,
            outcome,
            elapsed_ms = elapsed_ms(started),
            "bank operation completed"
        );
    }

    fn log_failure(
        &self,
        request_id: &str,
        action: &str,
        outcome: &str,
        started: Instant,
    ) {
        tracing::warn!(
            request_id = %request_id,
            tenant_id = %self.settings.tenant_id,
            action,
            outcome,
            elapsed_ms = elapsed_ms(started),
            "bank operation rejected"
        );
    }

    /// Every bank-channel result is recorded after its step has happened (a template stored,
    /// linked, rolled back or erased; a refusal decided), so it is durable: acknowledged, or
    /// kept in the audit outbox until it is.
    pub(super) async fn publish(
        &self,
        mut event: AuditEvent,
        started: Instant,
        operator: Option<&OperatorId>,
    ) {
        Self::attribute(&mut event, operator);

        self.audit.durable(event, started, None).await;
    }

    fn attribute(
        event: &mut AuditEvent,
        operator: Option<&OperatorId>,
    ) {
        if let Some(operator) = operator {
            event.reason = format!("{} bank_op={operator}", event.reason);
        }
    }

    async fn deny(
        &self,
        request_id: &str,
        reason: &str,
    ) {
        let event = self.event(request_id, EventKind::AccessDenied, reason);

        self.audit.best_effort(event, Instant::now(), None).await;
    }
}

#[cfg(test)]
#[path = "service_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "service_auth_tests.rs"]
mod auth_tests;
