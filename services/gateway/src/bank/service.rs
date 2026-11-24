use crate::SERVICE;
use crate::audit::AuditPublisher;
use crate::audit_outbox::AuditOutbox;
use crate::bank::auth::ApiKeyAuth;
use crate::bank::auth::Failure;
use crate::bank::auth::FailureThrottle;
use crate::bank::error::BankError;
use crate::bank::error::BankErrorKind;
use crate::bank::json::EnrolledJson;
use crate::bank::json::EnrollmentRequestJson;
use crate::bank::json::EnrollmentStatusJson;
use crate::bank::json::StoredEnrollment;
use crate::bank::json::ValidEnrollment;
use crate::bank::json::valid_customer_ref;
use crate::digest_key::DigestKey;
use crate::guard::RateLimiter;
use crate::operator_id::OperatorId;
use crate::problem::ProblemKind;
use crate::service::Clock;
use axum::http::HeaderMap;
use facepay_messaging::Bus;
use facepay_messaging::IdempotencyStore;
use facepay_proto::Subject;
use facepay_proto::facepay::audit::v1::AuditEvent;
use facepay_proto::facepay::audit::v1::EventKind;
use facepay_proto::facepay::biometrics::v1::ExtractPhotoRequest;
use facepay_proto::facepay::biometrics::v1::ExtractPhotoResponse;
use facepay_proto::facepay::biometrics::v1::ExtractResponse;
use facepay_proto::facepay::biometrics::v1::FaceSelection;
use facepay_proto::facepay::biometrics::v1::PhotoRefusal;
use facepay_proto::facepay::common::v1::Decision;
use facepay_proto::facepay::common::v1::Envelope;
use facepay_proto::facepay::common::v1::Outcome;
use facepay_proto::facepay::identity::v1::EnrollRequest;
use facepay_proto::facepay::identity::v1::EnrollResponse;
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

/// What a bank customer reference is linked with: the reference and the consent given for it.
struct Link<'a> {
    customer_ref: &'a str,
    consent: &'a facepay_store::Consent,
}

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
    settings: BankSettings,
    access: BankAccess,
    registry: Arc<dyn CustomerRegistry>,
    idempotency: Arc<dyn IdempotencyStore>,
    digest_key: DigestKey,
    bus: Bus,
    audit: AuditPublisher,
    clock: Clock,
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

fn header<'a>(
    headers: &'a HeaderMap,
    name: &str,
) -> Option<&'a str> {
    headers.get(name)?.to_str().ok()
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
            idempotency: stores.idempotency,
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
    fn operator(
        &self,
        headers: &HeaderMap,
    ) -> Result<Option<OperatorId>, BankErrorKind> {
        let mut values = headers.get_all("x-operator-id").iter();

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
            tracing::warn!("bank channel is busy; request refused");

            BankError::new(BankErrorKind::RateLimited)
                .for_request(request_id)
                .retry_after(1)
        })
    }

    /// Checks the API key and the rate limit; the router calls it once per request, before
    /// the body is read. A peer that used up its failure budget is refused BEFORE its key is
    /// compared. Refused keys are audited while the budget lasts and counted afterwards.
    #[tracing::instrument(skip_all, fields(request_id = %request_id))]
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
            .accepts(header(headers, "x-api-key").unwrap_or_default())
        {
            tracing::warn!("bank API key refused");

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
            tracing::warn!("bank rate limit reached");
            self.deny(&id, "BANK_RATE_LIMITED").await;

            return Err(BankError::new(BankErrorKind::RateLimited)
                .for_request(&id)
                .retry_after(wait));
        }

        Ok(())
    }

    /// Enrolls the customer from a photo. The caller has already admitted the request.
    #[tracing::instrument(skip_all, fields(request_id = %request_id))]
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
            Err(kind) => Err(*kind),
        };
        let mut event = self.event(&id, EventKind::Enrollment, "BANK_ENROLLMENT");

        match &result {
            Ok(done) if done.replayed => {}
            Ok(done) => {
                event.user_id.clone_from(&done.body.user_id);
                self.publish(event, started, attributed).await;
            }
            Err(kind) => {
                event.reason = format!("BANK_ENROLLMENT_{}", kind.code().to_uppercase());
                event.decision = Self::decision_of(*kind) as i32;
                self.publish(event, started, attributed).await;
            }
        }

        result.map_err(|kind| BankError::new(kind).for_request(&id))
    }

    /// The enrollment of one customer reference.
    #[tracing::instrument(skip_all, fields(request_id = %request_id))]
    pub(crate) async fn status(
        &self,
        request_id: Uuid,
        customer_ref: &str,
    ) -> Result<EnrollmentStatusJson, BankError> {
        let id = request_id.to_string();
        let fail = |kind: BankErrorKind| BankError::new(kind).for_request(&id);
        let record = self
            .lookup(customer_ref)
            .await
            .map_err(fail)?
            .filter(|record| !record.user_erased)
            .ok_or_else(|| fail(BankErrorKind::EnrollmentNotFound))?;

        EnrollmentStatusJson::new(customer_ref, &record).map_err(fail)
    }

    /// Erases every template of the customer and removes the link; the customer can be
    /// enrolled again later. The link is found whatever the state of its user, and the erase
    /// is idempotent, so a call that failed half way can simply be repeated.
    #[tracing::instrument(skip_all, fields(request_id = %request_id))]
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

                return Err(fail(kind));
            }
        };
        let operator = operator.as_ref();
        let record = self
            .lookup(customer_ref)
            .await
            .map_err(fail)?
            .ok_or_else(|| fail(BankErrorKind::EnrollmentNotFound))?;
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

        tracing::info!(user_id = %record.user_id, "bank customer erased");
        self.publish(event_for("BANK_ERASURE"), started, operator)
            .await;

        Ok(())
    }

    /// Links the customer reference to the new user; a template that cannot be linked is erased
    /// again, so no template exists without an owner the bank can revoke.
    async fn link_or_discard(
        &self,
        request_id: &str,
        link: &Link<'_>,
        user_id: Uuid,
        operator: Option<&OperatorId>,
    ) -> Result<(), BankErrorKind> {
        match self
            .registry
            .bind(
                self.settings.tenant_id,
                link.customer_ref,
                user_id,
                link.consent,
            )
            .await
        {
            Ok(true) => Ok(()),
            Ok(false) => {
                self.discard(request_id, user_id, operator).await;

                Err(BankErrorKind::CustomerAlreadyEnrolled)
            }
            Err(error) => {
                tracing::error!(%error, %user_id, "customer link may or may not be stored");
                self.audit_for_user(
                    request_id,
                    "BANK_ENROLLMENT_BIND_UNCERTAIN",
                    user_id,
                    operator,
                )
                .await;
                self.discard(request_id, user_id, operator).await;

                Err(BankErrorKind::TemporarilyUnavailable)
            }
        }
    }

    async fn enroll_admitted(
        &self,
        request_id: &str,
        headers: &HeaderMap,
        operator: Option<&OperatorId>,
        body: &[u8],
    ) -> Result<Enrolled, BankErrorKind> {
        let key = header(headers, "idempotency-key")
            .and_then(|value| Uuid::parse_str(value).ok())
            .ok_or(BankErrorKind::InvalidRequest)?;
        let request: EnrollmentRequestJson =
            serde_json::from_slice(body).map_err(|_| BankErrorKind::InvalidRequest)?;
        let enrollment = request.validate(self.settings.max_photo_bytes, (self.clock)())?;
        let digest = self.digest_of(&enrollment)?;
        let cache_key = format!("{}.{key}", self.settings.tenant_id);

        if let Some(stored) = self.recall(&cache_key).await? {
            if !enrollment.matches_digest(&self.digest_key, &stored.request_digest) {
                return Err(BankErrorKind::IdempotencyKeyReused);
            }

            let current = self.lookup(&enrollment.customer_ref).await?;

            if current.is_some_and(|record| {
                !record.user_erased && record.user_id.to_string() == stored.user_id
            }) {
                return Ok(Enrolled {
                    body: EnrolledJson {
                        user_id: stored.user_id,
                        status: "enrolled",
                    },
                    replayed: true,
                });
            }

            tracing::info!("idempotent answer is stale; the request is processed afresh");
        }

        if self
            .lookup(&enrollment.customer_ref)
            .await?
            .is_some_and(|record| !record.user_erased)
        {
            return Err(BankErrorKind::CustomerAlreadyEnrolled);
        }

        let ValidEnrollment {
            customer_ref,
            consent,
            format,
            photo,
        } = enrollment;
        let extraction = self.extract_face(request_id, photo, format as i32).await?;
        let user_id = self.enroll_template(request_id, extraction).await?;

        let link = Link {
            customer_ref: &customer_ref,
            consent: &consent,
        };

        self.link_or_discard(request_id, &link, user_id, operator)
            .await?;

        let stored = StoredEnrollment {
            customer_ref,
            user_id: user_id.to_string(),
            request_digest: digest,
        };

        if let Ok(value) = serde_json::to_vec(&stored)
            && let Err(error) = self.idempotency.remember(&cache_key, value).await
        {
            tracing::warn!(%error, "idempotent answer could not be stored");
        }

        tracing::info!(%user_id, "bank customer enrolled");

        Ok(Enrolled {
            body: EnrolledJson {
                user_id: stored.user_id,
                status: "enrolled",
            },
            replayed: false,
        })
    }

    /// The digest to store for `enrollment`. Failing to build one is an outage, never "no digest".
    fn digest_of(
        &self,
        enrollment: &ValidEnrollment,
    ) -> Result<String, BankErrorKind> {
        enrollment.digest(&self.digest_key).ok_or_else(|| {
            tracing::error!("the enrollment digest cannot be computed");

            BankErrorKind::TemporarilyUnavailable
        })
    }

    async fn recall(
        &self,
        cache_key: &str,
    ) -> Result<Option<StoredEnrollment>, BankErrorKind> {
        let stored = self.idempotency.recall(cache_key).await.map_err(|error| {
            tracing::error!(%error, "idempotency store unavailable");

            BankErrorKind::TemporarilyUnavailable
        })?;

        stored
            .map(|bytes| {
                serde_json::from_slice(&bytes).map_err(|_| {
                    tracing::error!("stored idempotent answer is unreadable");

                    BankErrorKind::TemporarilyUnavailable
                })
            })
            .transpose()
    }

    /// The link of a customer reference, whatever the state of its user.
    async fn lookup(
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

    /// Asks the worker for the one face of the photo. Success needs the whole extraction
    /// path to have said yes; anything else becomes the matching refusal.
    async fn extract_face(
        &self,
        request_id: &str,
        photo: Vec<u8>,
        format: i32,
    ) -> Result<ExtractResponse, BankErrorKind> {
        let response: ExtractPhotoResponse = self
            .bus
            .call(
                &Subject::EXTRACT_PHOTO,
                &ExtractPhotoRequest {
                    envelope: Some(Envelope::new(request_id, SERVICE)),
                    format,
                    data: photo,
                    selection: FaceSelection::ExactlyOne as i32,
                },
            )
            .await
            .map_err(|error| {
                tracing::error!(%error, "biometric-worker unreachable");

                BankErrorKind::TemporarilyUnavailable
            })?;
        let usable = response.outcome == Outcome::Ok as i32
            && response.extraction.as_ref().is_some_and(|extraction| {
                extraction.outcome == Outcome::Ok as i32
                    && !extraction.embedding.is_empty()
                    && extraction.model.is_some()
            });

        match response.extraction {
            Some(extraction) if usable => Ok(extraction),
            _ => Err(Self::photo_refusal(&response)),
        }
    }

    fn photo_refusal(response: &ExtractPhotoResponse) -> BankErrorKind {
        if response.outcome != Outcome::Rejected as i32 {
            return BankErrorKind::TemporarilyUnavailable;
        }

        if let Some(extraction) = &response.extraction {
            return match Decision::try_from(extraction.refusal) {
                Ok(Decision::LivenessFailed) => BankErrorKind::Liveness,
                Ok(Decision::QualityRejected) => BankErrorKind::Quality,
                _ => BankErrorKind::TemporarilyUnavailable,
            };
        }

        match PhotoRefusal::try_from(response.photo_refusal) {
            Ok(PhotoRefusal::ImageInvalid) => BankErrorKind::InvalidImage,
            Ok(PhotoRefusal::NoFace) => BankErrorKind::NoFace,
            Ok(PhotoRefusal::SeveralFaces) => BankErrorKind::SeveralFaces,
            Ok(PhotoRefusal::Quality) => BankErrorKind::Quality,
            _ => BankErrorKind::TemporarilyUnavailable,
        }
    }

    /// Stores the template under a new pseudonymous user. A face that already belongs to
    /// someone is refused without saying to whom.
    async fn enroll_template(
        &self,
        request_id: &str,
        extraction: ExtractResponse,
    ) -> Result<Uuid, BankErrorKind> {
        let enrolled: EnrollResponse = self
            .bus
            .call(
                &Subject::ENROLL,
                &EnrollRequest {
                    envelope: Some(Envelope::new(request_id, SERVICE)),
                    tenant_id: self.settings.tenant_id.to_string(),
                    terminal_id: String::new(),
                    user_id: String::new(),
                    display_name: String::new(),
                    embedding: extraction.embedding,
                    model: extraction.model,
                    liveness: extraction.liveness,
                    quality: extraction.quality,
                },
            )
            .await
            .map_err(|error| {
                tracing::error!(%error, "identity-service unreachable");

                BankErrorKind::TemporarilyUnavailable
            })?;

        match Outcome::try_from(enrolled.outcome) {
            Ok(Outcome::Ok) => Uuid::parse_str(&enrolled.user_id)
                .map_err(|_| BankErrorKind::TemporarilyUnavailable),
            Ok(Outcome::Rejected) => Err(match Decision::try_from(enrolled.refusal) {
                Ok(Decision::Ambiguous) => BankErrorKind::FaceAlreadyEnrolled,
                Ok(Decision::LivenessFailed) => BankErrorKind::Liveness,
                Ok(Decision::QualityRejected) => BankErrorKind::Quality,
                _ => BankErrorKind::TemporarilyUnavailable,
            }),
            _ => Err(BankErrorKind::TemporarilyUnavailable),
        }
    }

    async fn erase_user(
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

    /// Removes a template that could not be linked to a customer, so no template exists
    /// without an owner the bank can revoke. A failure here leaves an unlinked template: it
    /// is reported loudly and audited so a reconciliation can find it by user id.
    async fn discard(
        &self,
        request_id: &str,
        user_id: Uuid,
        operator: Option<&OperatorId>,
    ) {
        if self.erase_user(request_id, user_id).await.is_ok() {
            self.audit_for_user(request_id, "BANK_ENROLLMENT_ROLLED_BACK", user_id, operator)
                .await;
        } else {
            tracing::error!(%user_id, "an unlinked template could not be erased; reconciliation needed");
            self.audit_for_user(
                request_id,
                "BANK_ENROLLMENT_ROLLBACK_FAILED",
                user_id,
                operator,
            )
            .await;
        }
    }

    async fn audit_for_user(
        &self,
        request_id: &str,
        reason: &str,
        user_id: Uuid,
        operator: Option<&OperatorId>,
    ) {
        let mut event = self.event(request_id, EventKind::Erasure, reason);

        event.user_id = user_id.to_string();
        self.publish(event, Instant::now(), operator).await;
    }

    fn decision_of(kind: BankErrorKind) -> Decision {
        match kind {
            BankErrorKind::Liveness => Decision::LivenessFailed,
            BankErrorKind::Quality => Decision::QualityRejected,
            BankErrorKind::FaceAlreadyEnrolled => Decision::Ambiguous,
            _ => Decision::Unspecified,
        }
    }

    fn event(
        &self,
        request_id: &str,
        kind: EventKind,
        reason: &str,
    ) -> AuditEvent {
        AuditEvent {
            envelope: Some(Envelope::new(request_id, SERVICE)),
            kind: kind as i32,
            occurred_at: Some(facepay_proto::Timestamp {
                seconds: (self.clock)(),
                nanos: 0,
            }),
            tenant_id: self.settings.tenant_id.to_string(),
            reason: reason.to_owned(),
            ..AuditEvent::default()
        }
    }

    /// Every bank-channel result is recorded after its step has happened (a template stored,
    /// linked, rolled back or erased; a refusal decided), so it is durable: acknowledged, or
    /// kept in the audit outbox until it is. None is fail-closed: refusing an erasure because
    /// the audit stream is down would keep biometric data the customer asked to delete, and the
    /// link is already gone, so a retry would answer `enrollment_not_found` and never be
    /// audited at all.
    ///
    /// The operator the bank named is appended to the reason as ` bank_op=<id>` (the id's charset
    /// has no space or `=`, so the form parses back unambiguously; the name keeps it apart from
    /// the administrators' ` op=`, which is a different namespace). It is not a column: audit
    /// rows are chained over their existing fields only.
    async fn publish(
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
mod tests {
    use super::*;
    use crate::audit_outbox::AuditOutboxPolicy;
    use crate::bank::bank_router;
    use axum::body::Body;
    use axum::http::Request;
    use axum::http::StatusCode;
    use axum::http::header as http_header;
    use facepay_messaging::InMemoryIdempotencyStore;
    use facepay_messaging::InMemoryOutboxStore;
    use facepay_messaging::InMemoryTransport;
    use facepay_platform::Secret;
    use facepay_platform::testing::TestLogging;
    use facepay_store::Consent;
    use facepay_store::InMemoryCustomerRegistry;
    use std::net::Ipv4Addr;
    use std::time::Duration;
    use tower::ServiceExt;

    const NOW: i64 = 1_800_000_000;
    const API_KEY: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQ-_0123456789";
    const CUSTOMER: &str = "customer-1";

    struct Rig {
        service: BankService,
        idempotency: Arc<InMemoryIdempotencyStore>,
        registry: Arc<InMemoryCustomerRegistry>,
        transport: Arc<InMemoryTransport>,
        outbox: Arc<InMemoryOutboxStore>,
        tenant: Uuid,
        key: Uuid,
    }

    fn digest_key(byte: u8) -> DigestKey {
        DigestKey::from_bytes((0_u8..32).map(|index| index.wrapping_add(byte)).collect()).unwrap()
    }

    fn rig(key_byte: u8) -> Rig {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let tenant = Uuid::new_v4();
        let idempotency = Arc::new(InMemoryIdempotencyStore::new());
        let registry = Arc::new(InMemoryCustomerRegistry::new(Arc::new(|| NOW)));
        let transport = Arc::new(InMemoryTransport::new());
        let outbox = Arc::new(InMemoryOutboxStore::new());
        let service = BankService::new(
            BankSettings {
                tenant_id: tenant,
                max_photo_bytes: 1024,
                max_concurrent_requests: 4,
                request_timeout: Duration::from_secs(60),
            },
            BankAccess::new(
                ApiKeyAuth::new(&Secret::new(API_KEY)).unwrap(),
                RateLimiter::new(100, Duration::from_secs(60)),
                FailureThrottle::new(10, Duration::from_secs(60)),
            ),
            BankStores {
                registry: registry.clone(),
                idempotency: idempotency.clone(),
                digest_key: digest_key(key_byte),
                audit_outbox: Arc::new(AuditOutbox::new(
                    outbox.clone(),
                    Bus::new(transport.clone()),
                    Arc::new(|| NOW),
                    AuditOutboxPolicy::default(),
                )),
            },
            Bus::new(transport.clone()),
            Arc::new(|| NOW),
        );

        Rig {
            service,
            idempotency,
            registry,
            transport,
            outbox,
            tenant,
            key: Uuid::new_v4(),
        }
    }

    fn body() -> Vec<u8> {
        serde_json::json!({
            "customerRef": CUSTOMER,
            "consent": {
                "granted": true,
                "version": "v1",
                "grantedAt": "2027-01-01T00:00:00Z",
            },
            "photo": { "format": "png", "dataBase64": "AQIDBA==" },
        })
        .to_string()
        .into_bytes()
    }

    fn headers(key: Uuid) -> HeaderMap {
        let mut headers = HeaderMap::new();

        headers.insert("idempotency-key", key.to_string().parse().unwrap());

        headers
    }

    fn validated() -> ValidEnrollment {
        let request: EnrollmentRequestJson = serde_json::from_slice(&body()).unwrap();

        request.validate(1024, NOW).unwrap()
    }

    async fn store(
        rig: &Rig,
        user: Uuid,
        request_digest: String,
    ) {
        let stored = StoredEnrollment {
            customer_ref: CUSTOMER.to_owned(),
            user_id: user.to_string(),
            request_digest,
        };

        rig.idempotency
            .remember(
                &format!("{}.{}", rig.tenant, rig.key),
                serde_json::to_vec(&stored).unwrap(),
            )
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn a_retry_is_recognised_by_its_keyed_digest() {
        let rig = rig(1);
        let user = Uuid::new_v4();
        let consent = Consent {
            version: "v1".to_owned(),
            granted_at_unix: NOW - 1,
        };

        rig.registry
            .bind(rig.tenant, CUSTOMER, user, &consent)
            .await
            .unwrap();
        store(&rig, user, validated().digest(&digest_key(1)).unwrap()).await;

        let answer = rig
            .service
            .enroll(Uuid::new_v4(), &headers(rig.key), &body())
            .await
            .unwrap();

        assert!(answer.replayed);
        assert_eq!(answer.body.user_id, user.to_string());
    }

    #[tokio::test]
    async fn an_entry_with_the_old_unkeyed_digest_is_refused_without_failing() {
        let rig = rig(1);

        store(
            &rig,
            Uuid::new_v4(),
            "bGVnYWN5LXVua2V5ZWQtc2hhMjU2".to_owned(),
        )
        .await;

        let error = rig
            .service
            .enroll(Uuid::new_v4(), &headers(rig.key), &body())
            .await
            .unwrap_err();

        assert_eq!(error.kind(), BankErrorKind::IdempotencyKeyReused);
    }

    #[tokio::test]
    async fn a_digest_made_under_another_key_does_not_match() {
        let rig = rig(1);

        store(
            &rig,
            Uuid::new_v4(),
            validated().digest(&digest_key(2)).unwrap(),
        )
        .await;

        let error = rig
            .service
            .enroll(Uuid::new_v4(), &headers(rig.key), &body())
            .await
            .unwrap_err();

        assert_eq!(error.kind(), BankErrorKind::IdempotencyKeyReused);
    }

    fn audited(rig: &Rig) -> Vec<AuditEvent> {
        rig.transport
            .published()
            .iter()
            .map(|(_, payload)| prost::Message::decode(payload.clone()).unwrap())
            .collect()
    }

    #[tokio::test]
    async fn a_bank_result_the_stream_refuses_is_kept_in_the_outbox_and_delivered_later() {
        let rig = rig(1);

        rig.transport
            .fail_next_acks(2, facepay_messaging::AckFailure::Refused);

        let error = rig
            .service
            .enroll(Uuid::new_v4(), &HeaderMap::new(), &body())
            .await
            .unwrap_err();

        assert_eq!(error.kind(), BankErrorKind::InvalidRequest);
        assert_eq!(audited(&rig).len(), 0);

        let waiting = rig.outbox.ids();

        assert_eq!(waiting.len(), 1, "the refused event waits in the outbox");
        assert!(waiting[0].ends_with(":enrollment"));

        let (_stop, signal) = facepay_platform::ShutdownSignal::manual();
        let report = rig.service.audit.outbox().drain_once(&signal).await;
        let stored = audited(&rig);

        assert_eq!(report.delivered, 1);
        assert_eq!(stored.len(), 1);
        assert_eq!(stored[0].event_id, waiting[0]);
        assert_eq!(stored[0].reason, "BANK_ENROLLMENT_INVALID_REQUEST");
        assert_eq!(rig.outbox.ids().len(), 0);
    }

    #[tokio::test]
    async fn every_bank_event_carries_a_server_event_id() {
        let rig = rig(1);

        rig.service
            .enroll(Uuid::new_v4(), &HeaderMap::new(), &body())
            .await
            .unwrap_err();

        let stored = audited(&rig);

        assert_eq!(stored.len(), 1);

        let (server_id, kind) = stored[0].event_id.split_once(':').unwrap();

        assert!(Uuid::parse_str(server_id).is_ok());
        assert_eq!(kind, "enrollment");
    }

    #[tokio::test]
    async fn a_refused_api_key_is_audited_best_effort_and_never_enters_the_outbox() {
        let rig = rig(1);
        let mut headers = HeaderMap::new();

        headers.insert("x-api-key", "wrong".parse().unwrap());
        rig.transport
            .fail_next_acks(2, facepay_messaging::AckFailure::Refused);

        let error = rig
            .service
            .admit(Uuid::new_v4(), &headers, None)
            .await
            .unwrap_err();

        assert_eq!(error.kind(), BankErrorKind::ApiKeyInvalid);
        assert_eq!(rig.outbox.ids().len(), 0);
        assert_eq!(audited(&rig).len(), 0);
    }

    fn operator_headers(value: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();

        headers.insert("x-operator-id", value.parse().unwrap());

        headers
    }

    #[tokio::test]
    async fn the_bank_operator_is_recorded_in_the_audit_reason() {
        let rig = rig(1);

        rig.service
            .enroll(
                Uuid::new_v4(),
                &operator_headers("teller-17@branch.9"),
                &body(),
            )
            .await
            .unwrap_err();

        let stored = audited(&rig);

        assert_eq!(stored.len(), 1);
        assert_eq!(
            stored[0].reason,
            "BANK_ENROLLMENT_INVALID_REQUEST bank_op=teller-17@branch.9"
        );
    }

    #[tokio::test]
    async fn a_malformed_operator_header_is_refused_and_never_recorded() {
        let rig = rig(1);
        let too_long = "x".repeat(65);
        let mut twice = HeaderMap::new();

        twice.append("x-operator-id", "a".parse().unwrap());
        twice.append("x-operator-id", "b".parse().unwrap());

        for headers in [
            operator_headers("has space"),
            operator_headers("a=b"),
            operator_headers(&too_long),
            operator_headers(""),
            twice,
        ] {
            let error = rig
                .service
                .enroll(Uuid::new_v4(), &headers, &body())
                .await
                .unwrap_err();

            assert_eq!(error.kind(), BankErrorKind::InvalidRequest);
        }

        let stored = audited(&rig);

        assert_eq!(stored.len(), 5);
        assert!(
            stored
                .iter()
                .all(|event| event.reason == "BANK_ENROLLMENT_INVALID_REQUEST")
        );
    }

    #[tokio::test]
    async fn the_operator_header_is_optional_unless_the_deployment_requires_it() {
        let rig = rig(1);

        assert!(rig.service.operator(&HeaderMap::new()).unwrap().is_none());

        let strict = rig.service.with_required_operator_id(true);

        assert_eq!(
            strict.operator(&HeaderMap::new()).unwrap_err(),
            BankErrorKind::InvalidRequest
        );
        assert_eq!(
            strict
                .operator(&operator_headers("alice"))
                .unwrap()
                .map(|operator| operator.to_string()),
            Some("alice".to_owned())
        );
    }

    #[tokio::test]
    async fn an_erasure_records_the_bank_operator_and_a_bad_header_stops_it() {
        let rig = rig(1);
        let user = Uuid::new_v4();

        rig.registry
            .bind(
                rig.tenant,
                CUSTOMER,
                user,
                &Consent {
                    version: "v1".to_owned(),
                    granted_at_unix: NOW,
                },
            )
            .await
            .unwrap();
        rig.transport.serve(
            Subject::ERASE.name(),
            Arc::new(|_| {
                Box::pin(async {
                    bytes::Bytes::from(prost::Message::encode_to_vec(&EraseResponse {
                        outcome: Outcome::Ok as i32,
                        ..EraseResponse::default()
                    }))
                })
            }),
        );

        let refused = rig
            .service
            .erase(Uuid::new_v4(), &operator_headers("bad id"), CUSTOMER)
            .await
            .unwrap_err();

        assert_eq!(refused.kind(), BankErrorKind::InvalidRequest);
        assert!(
            rig.registry
                .customer(rig.tenant, CUSTOMER)
                .await
                .unwrap()
                .is_some(),
            "a refused request erased nothing"
        );

        rig.service
            .erase(Uuid::new_v4(), &operator_headers("alice"), CUSTOMER)
            .await
            .unwrap();

        let reasons: Vec<String> = audited(&rig)
            .into_iter()
            .map(|event| event.reason)
            .collect();

        assert_eq!(
            reasons,
            vec![
                "BANK_OPERATOR_INVALID".to_owned(),
                "BANK_ERASURE_REQUESTED bank_op=alice".to_owned(),
                "BANK_ERASURE bank_op=alice".to_owned()
            ]
        );
    }

    #[tokio::test]
    async fn an_erasure_whose_intent_cannot_be_stored_is_refused_and_erases_nothing() {
        let rig = rig(1);
        let erased = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = Arc::clone(&erased);

        rig.registry
            .bind(
                rig.tenant,
                CUSTOMER,
                Uuid::new_v4(),
                &Consent {
                    version: "v1".to_owned(),
                    granted_at_unix: NOW,
                },
            )
            .await
            .unwrap();
        rig.transport.serve(
            Subject::ERASE.name(),
            Arc::new(move |_| {
                flag.store(true, std::sync::atomic::Ordering::SeqCst);

                Box::pin(async {
                    bytes::Bytes::from(prost::Message::encode_to_vec(&EraseResponse {
                        outcome: Outcome::Ok as i32,
                        ..EraseResponse::default()
                    }))
                })
            }),
        );
        rig.transport
            .fail_next_acks(2, facepay_messaging::AckFailure::Refused);

        let refused = rig
            .service
            .erase(Uuid::new_v4(), &operator_headers("alice"), CUSTOMER)
            .await
            .unwrap_err();

        assert_eq!(refused.kind(), BankErrorKind::TemporarilyUnavailable);
        assert!(!erased.load(std::sync::atomic::Ordering::SeqCst));
        assert!(
            rig.registry
                .customer(rig.tenant, CUSTOMER)
                .await
                .unwrap()
                .is_some()
        );
    }

    fn rig_with_throttle(budget: u32) -> Rig {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let tenant = Uuid::new_v4();
        let idempotency = Arc::new(InMemoryIdempotencyStore::new());
        let registry = Arc::new(InMemoryCustomerRegistry::new(Arc::new(|| NOW)));
        let transport = Arc::new(InMemoryTransport::new());
        let outbox = Arc::new(InMemoryOutboxStore::new());
        let service = BankService::new(
            BankSettings {
                tenant_id: tenant,
                max_photo_bytes: 1024,
                max_concurrent_requests: 4,
                request_timeout: Duration::from_secs(60),
            },
            BankAccess::new(
                ApiKeyAuth::new(&Secret::new(API_KEY)).unwrap(),
                RateLimiter::new(100, Duration::from_secs(60)),
                FailureThrottle::new(budget, Duration::from_secs(60)),
            ),
            BankStores {
                registry: registry.clone(),
                idempotency: idempotency.clone(),
                digest_key: digest_key(1),
                audit_outbox: Arc::new(AuditOutbox::new(
                    outbox.clone(),
                    Bus::new(transport.clone()),
                    Arc::new(|| NOW),
                    AuditOutboxPolicy::default(),
                )),
            },
            Bus::new(transport.clone()),
            Arc::new(|| NOW),
        );

        Rig {
            service,
            idempotency,
            registry,
            transport,
            outbox,
            tenant,
            key: Uuid::new_v4(),
        }
    }

    fn api_key_headers(key: &str) -> HeaderMap {
        let mut map = HeaderMap::new();

        map.insert("x-api-key", key.parse().unwrap());

        map
    }

    #[tokio::test]
    async fn repeated_wrong_api_keys_lock_out_that_peer_even_for_a_valid_key() {
        let rig = rig_with_throttle(2);
        let peer_a = Some(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)));
        let peer_b = Some(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 2)));
        let wrong = api_key_headers("wrong-key");
        let valid = api_key_headers(API_KEY);

        assert_eq!(
            rig.service
                .admit(Uuid::new_v4(), &wrong, peer_a)
                .await
                .unwrap_err()
                .kind(),
            BankErrorKind::ApiKeyInvalid
        );
        assert_eq!(
            rig.service
                .admit(Uuid::new_v4(), &wrong, peer_a)
                .await
                .unwrap_err()
                .kind(),
            BankErrorKind::ApiKeyInvalid
        );

        let locked = rig
            .service
            .admit(Uuid::new_v4(), &valid, peer_a)
            .await
            .unwrap_err();

        assert_eq!(locked.kind(), BankErrorKind::RateLimited);
        assert!(locked.problem().retry_after_seconds.is_some());
        assert!(
            rig.service
                .admit(Uuid::new_v4(), &valid, peer_b)
                .await
                .is_ok()
        );

        let reasons: Vec<String> = audited(&rig)
            .into_iter()
            .map(|event| event.reason)
            .collect();

        assert_eq!(reasons, ["BANK_API_KEY_INVALID", "BANK_API_KEY_LOCKOUT"]);
    }

    #[tokio::test]
    async fn missing_empty_and_prefix_api_keys_are_refused() {
        let rig = rig(1);
        let prefix = &API_KEY[..API_KEY.len() - 1];
        let extended = format!("{API_KEY}x");
        let cases = [
            HeaderMap::new(),
            api_key_headers(""),
            api_key_headers(prefix),
            api_key_headers(&extended),
        ];

        for headers in &cases {
            let error = rig
                .service
                .admit(Uuid::new_v4(), headers, None)
                .await
                .unwrap_err();

            assert_eq!(error.kind(), BankErrorKind::ApiKeyInvalid);
        }
    }

    #[tokio::test]
    async fn bank_router_refuses_malformed_request_id_missing_key_and_oversized_body() {
        let rig = rig(1);
        let app = bank_router(Arc::new(rig.service));

        let bad_id = app
            .clone()
            .oneshot(
                Request::post("/bank/v1/enrollments")
                    .header("x-request-id", "not-a-uuid")
                    .header("x-api-key", API_KEY)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(bad_id.status(), StatusCode::BAD_REQUEST);
        assert_eq!(bad_id.headers()[http_header::CACHE_CONTROL], "no-store");
        assert!(
            Uuid::parse_str(bad_id.headers()["x-request-id"].to_str().unwrap()).is_ok(),
            "a fresh request id is minted when the caller's is invalid"
        );

        let no_key = app
            .clone()
            .oneshot(
                Request::post("/bank/v1/enrollments")
                    .header("content-length", "999999999")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(no_key.status(), StatusCode::UNAUTHORIZED);

        let too_large = app
            .oneshot(
                Request::post("/bank/v1/enrollments")
                    .header("x-api-key", API_KEY)
                    .header("content-length", "999999999")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(too_large.status(), StatusCode::PAYLOAD_TOO_LARGE);
    }
}
