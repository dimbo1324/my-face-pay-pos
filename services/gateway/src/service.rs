use crate::SERVICE;
use crate::api::EnrollmentRequestJson;
use crate::api::EnrollmentResponseJson;
use crate::api::IdentificationRequestJson;
use crate::api::IdentificationResponseJson;
use crate::api::PersonJson;
use crate::api::decision_name;
use crate::guard::RateLimiter;
use crate::guard::ReplayGuard;
use crate::idempotency::EnrollmentLedger;
use crate::problem::ApiError;
use crate::problem::ApiErrorKind;
use axum::http::HeaderMap;
use facepay_messaging::Bus;
use facepay_messaging::IdempotencyStore;
use facepay_proto::Subject;
use facepay_proto::facepay::audit::v1::AuditEvent;
use facepay_proto::facepay::audit::v1::EventKind;
use facepay_proto::facepay::biometrics::v1::ExtractRequest;
use facepay_proto::facepay::biometrics::v1::ExtractResponse;
use facepay_proto::facepay::common::v1::Decision;
use facepay_proto::facepay::common::v1::Envelope;
use facepay_proto::facepay::common::v1::Outcome;
use facepay_proto::facepay::common::v1::QualityReport;
use facepay_proto::facepay::identity::v1::EnrollRequest;
use facepay_proto::facepay::identity::v1::EnrollResponse;
use facepay_proto::facepay::identity::v1::EraseRequest;
use facepay_proto::facepay::identity::v1::EraseResponse;
use facepay_proto::facepay::identity::v1::IdentifyRequest;
use facepay_proto::facepay::identity::v1::IdentifyResponse;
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
        use std::fmt::Write as _;

        let digest = Sha256::digest(der);
        let mut hex = String::with_capacity(digest.len() * 2);

        for byte in &digest {
            let _ = write!(hex, "{byte:02x}");
        }

        Self(hex)
    }
}

/// The result of an enrollment request: the answer, and whether it is an earlier answer
/// repeated for the same idempotency key.
#[derive(Debug)]
pub(crate) struct EnrollmentOutcome {
    pub(crate) body: EnrollmentResponseJson,
    pub(crate) replayed: bool,
}

/// Seconds since the Unix epoch; injectable so tests control the clock.
pub type Clock = Arc<dyn Fn() -> i64 + Send + Sync>;

/// Who is being enrolled, as the terminal described them.
struct Candidate {
    user_id: Option<Uuid>,
    display_name: String,
    quality: QualityReport,
}

/// The three headers that make a request unique and fresh.
struct RequestMeta {
    request_id: Uuid,
    nonce: String,
    timestamp: i64,
}

/// Where the terminal API keeps its state: the terminal directory, and the store that makes
/// enrollment retries safe across gateway instances.
pub struct GatewayStores {
    pub directory: Arc<dyn Directory>,
    pub idempotency: Arc<dyn IdempotencyStore>,
}

impl std::fmt::Debug for GatewayStores {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter.write_str("GatewayStores")
    }
}

/// The terminal-facing logic: authenticate, guard, validate, call the services, audit.
pub struct GatewayService {
    pub(crate) directory: Arc<dyn Directory>,
    bus: Bus,
    replay: ReplayGuard,
    limiter: RateLimiter,
    clock: Clock,
    enrollments: EnrollmentLedger,
}

impl std::fmt::Debug for GatewayService {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter.write_str("GatewayService")
    }
}

fn header<'a>(
    headers: &'a HeaderMap,
    name: &str,
) -> Option<&'a str> {
    headers.get(name)?.to_str().ok()
}

impl GatewayService {
    pub fn new(
        stores: GatewayStores,
        bus: Bus,
        replay: ReplayGuard,
        limiter: RateLimiter,
        clock: Clock,
    ) -> Self {
        Self {
            directory: stores.directory,
            bus,
            replay,
            limiter,
            clock,
            enrollments: EnrollmentLedger::new(stores.idempotency),
        }
    }

    pub(crate) fn server_time(&self) -> String {
        OffsetDateTime::from_unix_timestamp((self.clock)())
            .ok()
            .and_then(|time| time.format(&Rfc3339).ok())
            .unwrap_or_default()
    }

    /// 1:N identification of the person in front of the terminal.
    #[tracing::instrument(skip_all)]
    pub(crate) async fn identify(
        &self,
        fingerprint: Option<&ClientCertFingerprint>,
        headers: &HeaderMap,
        body: &[u8],
    ) -> Result<IdentificationResponseJson, ApiError> {
        let started = Instant::now();
        let (terminal, meta) = self.admit(fingerprint, headers, false).await?;
        let request_id = meta.request_id.to_string();
        let fail = |kind: ApiErrorKind| ApiError::new(kind).for_request(&request_id);
        let request: IdentificationRequestJson =
            serde_json::from_slice(body).map_err(|_| fail(ApiErrorKind::InvalidRequest))?;
        let (crop, quality, liveness) = (
            request.crop.decode(),
            request.quality.to_proto(),
            request.liveness.to_proto(),
        );
        let (Some(crop), Some(quality), Some(liveness)) = (crop, quality, liveness) else {
            return Err(fail(ApiErrorKind::InvalidRequest));
        };

        let extracted = self
            .extract(&request_id, crop, quality, liveness)
            .await
            .map_err(fail)?;
        let mut audit = self.audit(&terminal, &request_id, EventKind::Identification);

        audit.liveness = extracted.liveness.as_ref().map_or(0, |l| l.verdict);
        audit.model.clone_from(&extracted.model);

        if extracted.outcome != Outcome::Ok as i32 {
            let decision = Self::refusal(&extracted)
                .ok_or_else(|| fail(ApiErrorKind::TemporarilyUnavailable))?;

            audit.decision = decision as i32;
            self.finish_audit(audit, started).await;

            return Ok(IdentificationResponseJson {
                request_id,
                decision: decision_name(decision),
                person: None,
            });
        }

        let identified: IdentifyResponse = self
            .bus
            .call(
                &Subject::IDENTIFY,
                &IdentifyRequest {
                    envelope: Some(Envelope::new(&request_id, SERVICE)),
                    tenant_id: terminal.tenant_id.to_string(),
                    terminal_id: terminal.id.to_string(),
                    embedding: extracted.embedding,
                    model: extracted.model,
                    liveness: extracted.liveness,
                },
            )
            .await
            .map_err(|error| {
                tracing::error!(%error, "identity-service unreachable");

                fail(ApiErrorKind::TemporarilyUnavailable)
            })?;
        let decision = Decision::try_from(identified.decision).unwrap_or(Decision::Unspecified);

        if identified.outcome == Outcome::Unavailable as i32 || decision == Decision::Unspecified {
            return Err(fail(ApiErrorKind::TemporarilyUnavailable));
        }

        audit.decision = decision as i32;
        audit.score = identified.best_score;

        if let Some(found) = &identified.r#match {
            audit.user_id.clone_from(&found.user_id);
            audit.template_id.clone_from(&found.template_id);
        }

        self.finish_audit(audit, started).await;

        let person = (decision == Decision::Matched)
            .then_some(identified.r#match.as_ref())
            .flatten()
            .map(|found| PersonJson {
                user_id: found.user_id.clone(),
                display_name: (!identified.display_name.is_empty())
                    .then(|| identified.display_name.clone()),
            });

        Ok(IdentificationResponseJson {
            request_id,
            decision: decision_name(decision),
            person,
        })
    }

    /// Registers a face; needs a terminal with the `enroll` permission. A retry with the same
    /// `Idempotency-Key` and the same body gets the first answer; the same key with another
    /// body is refused.
    #[tracing::instrument(skip_all)]
    pub(crate) async fn enroll(
        &self,
        fingerprint: Option<&ClientCertFingerprint>,
        headers: &HeaderMap,
        body: &[u8],
    ) -> Result<EnrollmentOutcome, ApiError> {
        let started = Instant::now();
        let (terminal, meta) = self.admit(fingerprint, headers, true).await?;
        let request_id = meta.request_id.to_string();
        let fail = |kind: ApiErrorKind| ApiError::new(kind).for_request(&request_id);
        let key = header(headers, "idempotency-key")
            .and_then(|value| Uuid::parse_str(value).ok())
            .ok_or_else(|| fail(ApiErrorKind::InvalidRequest))?;
        let scope = EnrollmentLedger::scope(&terminal, key);
        let digest = EnrollmentLedger::digest(body);

        if let Some(first) = self.enrollments.recall(&scope).await.map_err(fail)? {
            if first.request_digest != digest {
                return Err(fail(ApiErrorKind::IdempotencyKeyReused));
            }

            if self
                .still_enrolled(&terminal, &first.response)
                .await
                .map_err(fail)?
            {
                return Ok(EnrollmentOutcome {
                    body: first.response,
                    replayed: true,
                });
            }

            tracing::info!("idempotent answer is stale; the request is processed afresh");
        }

        let request: EnrollmentRequestJson =
            serde_json::from_slice(body).map_err(|_| fail(ApiErrorKind::InvalidRequest))?;
        let user_id = match request.user_id.as_deref() {
            Some(id) => Some(Uuid::parse_str(id).map_err(|_| fail(ApiErrorKind::InvalidRequest))?),
            None => None,
        };
        let (crop, quality, liveness) = (
            request.crop.decode(),
            request.quality.to_proto(),
            request.liveness.to_proto(),
        );
        let (Some(crop), Some(quality), Some(liveness)) = (crop, quality, liveness) else {
            return Err(fail(ApiErrorKind::InvalidRequest));
        };

        let extracted = self
            .extract(&request_id, crop, quality, liveness)
            .await
            .map_err(fail)?;
        let mut audit = self.audit(&terminal, &request_id, EventKind::Enrollment);

        audit.liveness = extracted.liveness.as_ref().map_or(0, |l| l.verdict);
        audit.model.clone_from(&extracted.model);

        let response = if extracted.outcome == Outcome::Ok as i32 {
            let candidate = Candidate {
                user_id,
                display_name: request.display_name.clone().unwrap_or_default(),
                quality,
            };

            self.enroll_extracted(&terminal, extracted, candidate, &mut audit)
                .await
                .map_err(fail)?
        } else {
            let refusal = Self::refusal(&extracted)
                .ok_or_else(|| fail(ApiErrorKind::TemporarilyUnavailable))?;

            audit.decision = refusal as i32;

            EnrollmentResponseJson {
                request_id: request_id.clone(),
                accepted: false,
                refusal: Some(decision_name(refusal).to_owned()),
                user_id: None,
                template_id: None,
                duplicate_of_user_id: None,
            }
        };

        self.finish_audit(audit, started).await;
        self.enrollments.remember(&scope, digest, &response).await;

        Ok(EnrollmentOutcome {
            body: response,
            replayed: false,
        })
    }

    /// Whether a stored enrollment answer still holds: an accepted one names a user, who may
    /// have been erased since. A refusal names nobody and always holds.
    async fn still_enrolled(
        &self,
        terminal: &TerminalRecord,
        stored: &EnrollmentResponseJson,
    ) -> Result<bool, ApiErrorKind> {
        let Some(user) = stored
            .user_id
            .as_deref()
            .filter(|_| stored.accepted)
            .and_then(|id| Uuid::parse_str(id).ok())
        else {
            return Ok(true);
        };

        self.directory
            .user_exists(terminal.tenant_id, user)
            .await
            .map_err(|error| {
                tracing::error!(%error, "user lookup failed");

                ApiErrorKind::TemporarilyUnavailable
            })
    }

    /// Sends a successfully extracted face to the identity service for enrollment.
    async fn enroll_extracted(
        &self,
        terminal: &TerminalRecord,
        extracted: ExtractResponse,
        candidate: Candidate,
        audit: &mut AuditEvent,
    ) -> Result<EnrollmentResponseJson, ApiErrorKind> {
        let request_id = audit
            .envelope
            .as_ref()
            .map_or_else(String::new, |envelope| envelope.request_id.clone());
        let enrolled: EnrollResponse = self
            .bus
            .call(
                &Subject::ENROLL,
                &EnrollRequest {
                    envelope: Some(Envelope::new(&request_id, SERVICE)),
                    tenant_id: terminal.tenant_id.to_string(),
                    terminal_id: terminal.id.to_string(),
                    user_id: candidate
                        .user_id
                        .map(|id| id.to_string())
                        .unwrap_or_default(),
                    display_name: candidate.display_name,
                    embedding: extracted.embedding,
                    model: extracted.model,
                    liveness: extracted.liveness,
                    quality: Some(candidate.quality),
                },
            )
            .await
            .map_err(|error| {
                tracing::error!(%error, "identity-service unreachable");

                ApiErrorKind::TemporarilyUnavailable
            })?;

        if enrolled.outcome == Outcome::Unavailable as i32 {
            return Err(ApiErrorKind::TemporarilyUnavailable);
        }

        audit.user_id.clone_from(&enrolled.user_id);
        audit.template_id.clone_from(&enrolled.template_id);
        audit.decision = enrolled.refusal;

        Ok(Self::enrollment_json(&request_id, &enrolled))
    }

    /// Erases a user and every template; needs the `enroll` permission.
    #[tracing::instrument(skip_all)]
    pub(crate) async fn erase(
        &self,
        fingerprint: Option<&ClientCertFingerprint>,
        headers: &HeaderMap,
        user_id: &str,
    ) -> Result<(), ApiError> {
        let started = Instant::now();
        let (terminal, meta) = self.admit(fingerprint, headers, true).await?;
        let request_id = meta.request_id.to_string();
        let fail = |kind: ApiErrorKind| ApiError::new(kind).for_request(&request_id);
        let user = Uuid::parse_str(user_id).map_err(|_| fail(ApiErrorKind::InvalidRequest))?;
        let answer: EraseResponse = self
            .bus
            .call(
                &Subject::ERASE,
                &EraseRequest {
                    envelope: Some(Envelope::new(&request_id, SERVICE)),
                    tenant_id: terminal.tenant_id.to_string(),
                    user_id: user.to_string(),
                },
            )
            .await
            .map_err(|_| fail(ApiErrorKind::TemporarilyUnavailable))?;

        match Outcome::try_from(answer.outcome) {
            Ok(Outcome::Ok) => {}
            Ok(Outcome::Rejected) => return Err(fail(ApiErrorKind::InvalidRequest)),
            _ => return Err(fail(ApiErrorKind::TemporarilyUnavailable)),
        }

        let mut audit = self.audit(&terminal, &request_id, EventKind::Erasure);

        audit.user_id = user.to_string();
        self.finish_audit(audit, started).await;

        Ok(())
    }

    /// Authenticates the terminal and applies the replay and rate guards. A refusal here is
    /// also audited as `ACCESS_DENIED` when the terminal is known.
    async fn admit(
        &self,
        fingerprint: Option<&ClientCertFingerprint>,
        headers: &HeaderMap,
        needs_enroll: bool,
    ) -> Result<(TerminalRecord, RequestMeta), ApiError> {
        let unauthorized = || ApiError::new(ApiErrorKind::TerminalUnauthorized);
        let fingerprint = fingerprint.ok_or_else(unauthorized)?;
        let terminal = self
            .directory
            .terminal_by_fingerprint(&fingerprint.0)
            .await
            .map_err(|error| {
                tracing::error!(%error, "terminal lookup failed");

                ApiError::new(ApiErrorKind::TemporarilyUnavailable)
            })?
            .ok_or_else(unauthorized)?;
        let meta = Self::meta(headers)?;
        let request_id = meta.request_id.to_string();
        let denied = |kind: ApiErrorKind| ApiError::new(kind).for_request(&request_id);

        if needs_enroll && !terminal.can_enroll {
            self.deny(&terminal, &request_id, "TERMINAL_FORBIDDEN")
                .await;

            return Err(denied(ApiErrorKind::TerminalForbidden));
        }

        if let Err(kind) = self
            .replay
            .check(terminal.id, &meta.nonce, meta.timestamp, (self.clock)())
            .await
        {
            self.deny(&terminal, &request_id, &kind.code().to_uppercase())
                .await;

            return Err(denied(kind));
        }

        if let Err(error) = self.limiter.check(terminal.id, Instant::now()) {
            self.deny(&terminal, &request_id, "RATE_LIMITED").await;

            return Err(error.for_request(&request_id));
        }

        Ok((terminal, meta))
    }

    fn meta(headers: &HeaderMap) -> Result<RequestMeta, ApiError> {
        let invalid = || ApiError::new(ApiErrorKind::InvalidRequest);
        let request_id = header(headers, "x-request-id")
            .and_then(|v| Uuid::parse_str(v).ok())
            .ok_or_else(invalid)?;
        let nonce = header(headers, "x-nonce")
            .filter(|nonce| {
                (22..=64).contains(&nonce.len())
                    && nonce
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            })
            .ok_or_else(|| invalid().for_request(&request_id.to_string()))?;
        let timestamp = header(headers, "x-timestamp")
            .and_then(|v| OffsetDateTime::parse(v, &Rfc3339).ok())
            .map(OffsetDateTime::unix_timestamp)
            .ok_or_else(|| invalid().for_request(&request_id.to_string()))?;

        Ok(RequestMeta {
            request_id,
            nonce: nonce.to_owned(),
            timestamp,
        })
    }

    async fn extract(
        &self,
        request_id: &str,
        crop: facepay_proto::facepay::common::v1::FaceCrop,
        quality: QualityReport,
        liveness: facepay_proto::facepay::common::v1::LivenessResult,
    ) -> Result<ExtractResponse, ApiErrorKind> {
        self.bus
            .call(
                &Subject::EXTRACT,
                &ExtractRequest {
                    envelope: Some(Envelope::new(request_id, SERVICE)),
                    crop: Some(crop),
                    terminal_quality: Some(quality),
                    terminal_liveness: Some(liveness),
                },
            )
            .await
            .map_err(|error| {
                tracing::error!(%error, "biometric-worker unreachable");

                ApiErrorKind::TemporarilyUnavailable
            })
    }

    /// The refusal a worker answer carries, when it is a decision rather than an outage.
    fn refusal(extracted: &ExtractResponse) -> Option<Decision> {
        if extracted.outcome != Outcome::Rejected as i32 {
            return None;
        }

        Decision::try_from(extracted.refusal)
            .ok()
            .filter(|decision| *decision != Decision::Unspecified)
    }

    fn enrollment_json(
        request_id: &str,
        enrolled: &EnrollResponse,
    ) -> EnrollmentResponseJson {
        let accepted = enrolled.outcome == Outcome::Ok as i32;
        let non_empty = |value: &str| (!value.is_empty()).then(|| value.to_owned());

        EnrollmentResponseJson {
            request_id: request_id.to_owned(),
            accepted,
            refusal: (!accepted).then(|| {
                decision_name(Decision::try_from(enrolled.refusal).unwrap_or(Decision::Unspecified))
                    .to_owned()
            }),
            user_id: non_empty(&enrolled.user_id),
            template_id: non_empty(&enrolled.template_id),
            duplicate_of_user_id: enrolled
                .duplicate_of
                .as_ref()
                .map(|found| found.user_id.clone()),
        }
    }

    fn audit(
        &self,
        terminal: &TerminalRecord,
        request_id: &str,
        kind: EventKind,
    ) -> AuditEvent {
        AuditEvent {
            envelope: Some(Envelope::new(request_id, SERVICE)),
            kind: kind as i32,
            occurred_at: Some(prost_types_timestamp((self.clock)())),
            tenant_id: terminal.tenant_id.to_string(),
            terminal_id: terminal.id.to_string(),
            ..AuditEvent::default()
        }
    }

    async fn finish_audit(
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
        terminal: &TerminalRecord,
        request_id: &str,
        reason: &str,
    ) {
        let mut event = self.audit(terminal, request_id, EventKind::AccessDenied);

        event.reason = reason.to_owned();

        self.finish_audit(event, Instant::now()).await;
    }
}

fn prost_types_timestamp(seconds: i64) -> facepay_proto::Timestamp {
    facepay_proto::Timestamp { seconds, nanos: 0 }
}
