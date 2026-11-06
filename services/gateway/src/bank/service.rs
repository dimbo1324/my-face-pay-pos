use crate::SERVICE;
use crate::bank::auth::ApiKeyAuth;
use crate::bank::error::BankError;
use crate::bank::error::BankErrorKind;
use crate::bank::json::EnrolledJson;
use crate::bank::json::EnrollmentRequestJson;
use crate::bank::json::EnrollmentStatusJson;
use crate::bank::json::StoredEnrollment;
use crate::bank::json::ValidEnrollment;
use crate::bank::json::valid_customer_ref;
use crate::guard::RateLimiter;
use crate::problem::ApiError;
use crate::problem::ApiErrorKind;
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
use std::sync::Arc;
use std::time::Instant;
use uuid::Uuid;

/// Who may call the bank channel and how often.
#[derive(Debug)]
pub struct BankAccess {
    pub auth: ApiKeyAuth,
    /// Requests per window across the partner's valid calls.
    pub limiter: RateLimiter,
    /// Failed key attempts per window; beyond it further failures answer `rate_limited`
    /// instead of `api_key_invalid` and are no longer audited.
    pub failures: RateLimiter,
}

/// Deployment settings of the bank channel.
#[derive(Debug, Clone, Copy)]
pub struct BankSettings {
    /// The tenant every bank customer belongs to.
    pub tenant_id: Uuid,
    pub max_photo_bytes: usize,
}

/// Where the bank channel keeps its state.
#[allow(missing_debug_implementations)]
pub struct BankStores {
    pub registry: Arc<dyn CustomerRegistry>,
    pub idempotency: Arc<dyn IdempotencyStore>,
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
    bus: Bus,
    clock: Clock,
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
            settings,
            access,
            registry: stores.registry,
            idempotency: stores.idempotency,
            bus,
            clock,
        }
    }

    pub(crate) fn max_photo_bytes(&self) -> usize {
        self.settings.max_photo_bytes
    }

    /// Enrolls the customer from a photo.
    #[tracing::instrument(skip_all, fields(request_id = %request_id))]
    pub(crate) async fn enroll(
        &self,
        request_id: Uuid,
        headers: &HeaderMap,
        body: &[u8],
    ) -> Result<Enrolled, BankError> {
        let started = Instant::now();
        let id = request_id.to_string();

        self.admit(&id, headers).await?;

        let result = self.enroll_admitted(&id, headers, body).await;
        let mut event = self.event(&id, EventKind::Enrollment, "BANK_ENROLLMENT");

        match &result {
            Ok(done) if done.replayed => {}
            Ok(done) => {
                event.user_id.clone_from(&done.body.user_id);
                self.publish(event, started).await;
            }
            Err(kind) => {
                event.reason = format!("BANK_ENROLLMENT_{}", kind.code().to_uppercase());
                event.decision = Self::decision_of(*kind) as i32;
                self.publish(event, started).await;
            }
        }

        result.map_err(|kind| BankError::new(kind).for_request(&id))
    }

    /// The enrollment of one customer reference.
    #[tracing::instrument(skip_all, fields(request_id = %request_id))]
    pub(crate) async fn status(
        &self,
        request_id: Uuid,
        headers: &HeaderMap,
        customer_ref: &str,
    ) -> Result<EnrollmentStatusJson, BankError> {
        let id = request_id.to_string();

        self.admit(&id, headers).await?;

        let record = self
            .lookup(customer_ref)
            .await
            .map_err(|kind| BankError::new(kind).for_request(&id))?
            .ok_or_else(|| BankError::new(BankErrorKind::EnrollmentNotFound).for_request(&id))?;

        Ok(EnrollmentStatusJson::new(customer_ref, &record))
    }

    /// Erases every template of the customer and removes the link; the customer can be
    /// enrolled again later.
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

        self.admit(&id, headers).await?;

        let record = self
            .lookup(customer_ref)
            .await
            .map_err(fail)?
            .ok_or_else(|| fail(BankErrorKind::EnrollmentNotFound))?;

        self.erase_user(&id, record.user_id).await.map_err(fail)?;
        self.registry
            .unbind(self.settings.tenant_id, customer_ref)
            .await
            .map_err(|error| {
                tracing::error!(%error, "customer link could not be removed");

                fail(BankErrorKind::TemporarilyUnavailable)
            })?;

        let mut event = self.event(&id, EventKind::Erasure, "BANK_ERASURE");

        event.user_id = record.user_id.to_string();
        self.publish(event, started).await;

        Ok(())
    }

    /// Checks the API key and the rate limits. A refused key is audited as `ACCESS_DENIED`
    /// while the failure budget lasts.
    async fn admit(
        &self,
        request_id: &str,
        headers: &HeaderMap,
    ) -> Result<(), BankError> {
        let fail = |kind: BankErrorKind| BankError::new(kind).for_request(request_id);

        if !self
            .access
            .auth
            .accepts(header(headers, "x-api-key").unwrap_or_default())
        {
            if let Err(error) = self.access.failures.check(Uuid::nil(), Instant::now()) {
                return Err(Self::limited(&error, request_id));
            }

            self.deny(request_id, "BANK_API_KEY_INVALID").await;

            return Err(fail(BankErrorKind::ApiKeyInvalid));
        }

        if let Err(error) = self
            .access
            .limiter
            .check(self.settings.tenant_id, Instant::now())
        {
            self.deny(request_id, "BANK_RATE_LIMITED").await;

            return Err(Self::limited(&error, request_id));
        }

        Ok(())
    }

    fn limited(
        error: &ApiError,
        request_id: &str,
    ) -> BankError {
        if error.kind() != ApiErrorKind::RateLimited {
            return BankError::new(BankErrorKind::TemporarilyUnavailable).for_request(request_id);
        }

        let limited = BankError::new(BankErrorKind::RateLimited).for_request(request_id);

        match error.problem().retry_after_seconds {
            Some(seconds) => limited.retry_after(seconds),
            None => limited,
        }
    }

    async fn enroll_admitted(
        &self,
        request_id: &str,
        headers: &HeaderMap,
        body: &[u8],
    ) -> Result<Enrolled, BankErrorKind> {
        let key = header(headers, "idempotency-key")
            .and_then(|value| Uuid::parse_str(value).ok())
            .ok_or(BankErrorKind::InvalidRequest)?;
        let request: EnrollmentRequestJson =
            serde_json::from_slice(body).map_err(|_| BankErrorKind::InvalidRequest)?;
        let ValidEnrollment {
            customer_ref,
            consent,
            format,
            photo,
        } = request.validate(self.settings.max_photo_bytes, (self.clock)())?;
        let cache_key = format!("{}.{key}", self.settings.tenant_id);

        if let Some(stored) = self.recall(&cache_key).await? {
            return if stored.customer_ref == customer_ref {
                Ok(Enrolled {
                    body: EnrolledJson {
                        user_id: stored.user_id,
                        status: "enrolled",
                    },
                    replayed: true,
                })
            } else {
                Err(BankErrorKind::IdempotencyKeyReused)
            };
        }

        if self.lookup(&customer_ref).await?.is_some() {
            return Err(BankErrorKind::CustomerAlreadyEnrolled);
        }

        let extraction = self.extract_face(request_id, photo, format as i32).await?;
        let user_id = self.enroll_template(request_id, extraction).await?;

        match self
            .registry
            .bind(self.settings.tenant_id, &customer_ref, user_id, &consent)
            .await
        {
            Ok(true) => {}
            Ok(false) => {
                self.discard(request_id, user_id).await;

                return Err(BankErrorKind::CustomerAlreadyEnrolled);
            }
            Err(error) => {
                tracing::error!(%error, "customer link could not be stored");
                self.discard(request_id, user_id).await;

                return Err(BankErrorKind::TemporarilyUnavailable);
            }
        }

        let stored = StoredEnrollment {
            customer_ref,
            user_id: user_id.to_string(),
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
    /// without an owner the bank can revoke.
    async fn discard(
        &self,
        request_id: &str,
        user_id: Uuid,
    ) {
        match self.erase_user(request_id, user_id).await {
            Ok(()) => {
                let mut event = self.event(
                    request_id,
                    EventKind::Erasure,
                    "BANK_ENROLLMENT_ROLLED_BACK",
                );

                event.user_id = user_id.to_string();
                self.publish(event, Instant::now()).await;
            }
            Err(_) => {
                tracing::error!(%user_id, "an unlinked template could not be erased");
            }
        }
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

    async fn publish(
        &self,
        mut event: AuditEvent,
        started: Instant,
    ) {
        event.latency_ms = u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX);

        if let Err(error) = self.bus.emit(&Subject::AUDIT_EVENT, &event).await {
            tracing::error!(%error, "audit event could not be published");
        }
    }

    async fn deny(
        &self,
        request_id: &str,
        reason: &str,
    ) {
        let event = self.event(request_id, EventKind::AccessDenied, reason);

        self.publish(event, Instant::now()).await;
    }
}
