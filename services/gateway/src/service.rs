use crate::SERVICE;
use crate::api::EnrollmentRequestJson;
use crate::api::EnrollmentResponseJson;
use crate::api::IdentificationRequestJson;
use crate::api::IdentificationResponseJson;
use crate::api::PersonJson;
use crate::api::decision_name;
use crate::audit_outbox::AuditOutbox;
use crate::decision::DECISION_VALIDITY_SECONDS;
use crate::decision::DecisionLedger;
use crate::digest_key::DigestKey;
use crate::guard::RateLimiter;
use crate::guard::ReplayGuard;
use crate::idempotency::EnrollmentLedger;
use crate::metrics::GatewayMetrics;
use crate::problem::ApiError;
use crate::problem::ApiErrorKind;
use axum::http::HeaderMap;
use facepay_messaging::Bus;
use facepay_messaging::DecisionStore;
use facepay_messaging::IdempotencyStore;
use facepay_messaging::MessagingError;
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

/// The request timeout when none is configured.
const DEFAULT_REQUEST_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(60);

/// Tries an audit event this many times before giving up: the second try costs little and is
/// safe, the stream drops duplicates.
const AUDIT_ATTEMPTS: u32 = 2;

/// Seconds since the Unix epoch; injectable so tests control the clock.
pub type Clock = Arc<dyn Fn() -> i64 + Send + Sync>;

/// Who is being enrolled, as the terminal described them.
struct Candidate {
    user_id: Option<Uuid>,
    display_name: String,
    quality: QualityReport,
}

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

/// The terminal-facing logic: authenticate, guard, validate, call the services, audit.
pub struct GatewayService {
    pub(crate) directory: Arc<dyn Directory>,
    bus: Bus,
    pub(crate) payment_bus: Bus,
    replay: ReplayGuard,
    limiter: RateLimiter,
    pub(crate) clock: Clock,
    enrollments: EnrollmentLedger,
    pub(crate) decisions: DecisionLedger,
    audit_outbox: Arc<AuditOutbox>,
    request_timeout: std::time::Duration,
    pub(crate) metrics: GatewayMetrics,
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
            payment_bus: bus.clone(),
            bus,
            replay,
            limiter,
            clock,
            enrollments: EnrollmentLedger::new(stores.idempotency, stores.enrollment_digest_key),
            decisions: DecisionLedger::new(stores.decisions),
            audit_outbox: stores.audit_outbox,
            request_timeout: DEFAULT_REQUEST_TIMEOUT,
            metrics: GatewayMetrics::detached(),
        }
    }

    /// Records requests, outcomes and refusals into `metrics` (unexported by default).
    #[must_use]
    pub fn with_metrics(
        mut self,
        metrics: GatewayMetrics,
    ) -> Self {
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

    pub(crate) fn request_timeout(&self) -> std::time::Duration {
        self.request_timeout
    }

    /// The outbox whose drain task the caller runs for the lifetime of the service.
    pub fn audit_outbox(&self) -> &Arc<AuditOutbox> {
        &self.audit_outbox
    }

    /// Tells the decision ledger how long the payment adapter is awaited, so a retry of a
    /// payment is accepted for as long as the first attempt may still have been in flight.
    #[must_use]
    pub fn with_payment_timeout(
        mut self,
        payment_timeout: std::time::Duration,
    ) -> Self {
        self.decisions = self.decisions.with_payment_timeout(payment_timeout);
        self
    }

    /// Sends payment requests over `bus` instead of the general one. The payment adapter
    /// legitimately takes as long as the bank does, so its bus needs a longer request timeout
    /// than the biometric calls.
    #[must_use]
    pub fn with_payment_bus(
        mut self,
        bus: Bus,
    ) -> Self {
        self.payment_bus = bus;
        self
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
            self.audit_required(audit, started).await.map_err(fail)?;
            self.metrics.identified(decision_name(decision));

            return Ok(IdentificationResponseJson {
                request_id,
                decision: decision_name(decision),
                person: None,
                decision_expires_at: None,
            });
        }

        let (identified, decision) = self
            .search(&terminal, &request_id, extracted)
            .await
            .map_err(fail)?;

        audit.decision = decision as i32;
        audit.score = identified.best_score;

        if let Some(found) = &identified.r#match {
            audit.user_id.clone_from(&found.user_id);
            audit.template_id.clone_from(&found.template_id);
        }

        let payer = (decision == Decision::Matched)
            .then_some(identified.r#match.as_ref())
            .flatten();

        // The identification is on record before the terminal hears of it, and a `matched`
        // answer can pay only after that record exists.
        self.audit_required(audit, started).await.map_err(fail)?;

        let decision_expires_at = match payer {
            Some(found) => Some(
                self.bind_decision(&terminal, meta.request_id, &found.user_id)
                    .await
                    .map_err(fail)?,
            ),
            None => None,
        };
        let person = payer.map(|found| PersonJson {
            user_id: found.user_id.clone(),
            display_name: (!identified.display_name.is_empty())
                .then(|| identified.display_name.clone()),
        });

        self.metrics.identified(decision_name(decision));

        Ok(IdentificationResponseJson {
            request_id,
            decision: decision_name(decision),
            person,
            decision_expires_at,
        })
    }

    /// Asks the identity service who the extracted face belongs to. An unreachable service or
    /// an answer without a decision is an outage, never a decision.
    async fn search(
        &self,
        terminal: &TerminalRecord,
        request_id: &str,
        extracted: ExtractResponse,
    ) -> Result<(IdentifyResponse, Decision), ApiErrorKind> {
        let identified: IdentifyResponse = self
            .bus
            .call(
                &Subject::IDENTIFY,
                &IdentifyRequest {
                    envelope: Some(Envelope::new(request_id, SERVICE)),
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

                ApiErrorKind::TemporarilyUnavailable
            })?;
        let decision = Decision::try_from(identified.decision).unwrap_or(Decision::Unspecified);

        if identified.outcome == Outcome::Unavailable as i32 || decision == Decision::Unspecified {
            return Err(ApiErrorKind::TemporarilyUnavailable);
        }

        Ok((identified, decision))
    }

    /// Stores the decision a payment may spend and returns the instant it stops being usable
    /// (RFC 3339, UTC). A request id that already has a decision is a reused id.
    async fn bind_decision(
        &self,
        terminal: &TerminalRecord,
        identification_request_id: Uuid,
        user_id: &str,
    ) -> Result<String, ApiErrorKind> {
        let user = Uuid::parse_str(user_id).map_err(|_| {
            tracing::error!("identity-service answered a user id that is not a UUID");

            ApiErrorKind::TemporarilyUnavailable
        })?;
        let now = (self.clock)();

        if !self
            .decisions
            .issue(terminal, identification_request_id, user, now)
            .await?
        {
            return Err(ApiErrorKind::RequestReplayed);
        }

        Ok(
            OffsetDateTime::from_unix_timestamp(now + DECISION_VALIDITY_SECONDS)
                .ok()
                .and_then(|time| time.format(&Rfc3339).ok())
                .unwrap_or_default(),
        )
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
        let digest = self.enrollments.digest(body).map_err(fail)?;

        if let Some(first) = self.enrollments.recall(&scope).await.map_err(fail)? {
            if !self.enrollments.matches(&first, body) {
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

        if let Some(user) = user_id {
            self.require_creator(&terminal, user, &request_id).await?;
        }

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

        // The enrollment has happened and cannot be taken back, and a retry would be refused
        // as a duplicate of the face just enrolled. So the terminal still gets its answer; an
        // event the stream does not acknowledge goes to the audit outbox.
        self.audit_durable(audit, started, None).await;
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

        self.require_creator(&terminal, user, &request_id).await?;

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

        // Erasing twice is harmless and the audit event is deduplicated by its id, so when the
        // event cannot be stored the terminal is told to try again instead of being told the
        // erasure is on record.
        self.audit_required(audit, started).await.map_err(fail)?;

        Ok(())
    }

    /// A terminal may extend or erase only users it created itself. A user of the bank
    /// channel, of another terminal, of another tenant or one that does not exist is refused
    /// the same way, so the answer says nothing about who exists.
    async fn require_creator(
        &self,
        terminal: &TerminalRecord,
        user: Uuid,
        request_id: &str,
    ) -> Result<(), ApiError> {
        let created = self
            .directory
            .user_created_by_terminal(terminal.tenant_id, user, terminal.id)
            .await
            .map_err(|error| {
                tracing::error!(%error, "user lookup failed");

                ApiError::new(ApiErrorKind::TemporarilyUnavailable).for_request(request_id)
            })?;

        if created {
            return Ok(());
        }

        self.deny(terminal, request_id, "USER_NOT_CREATED_BY_TERMINAL")
            .await;

        Err(ApiError::new(ApiErrorKind::TerminalForbidden).for_request(request_id))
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
            self.metrics.admission_refused("unauthorized");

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
                self.metrics.admission_refused("unauthorized");

                unauthorized()
            })?;
        let meta = Self::meta(headers)?;
        let request_id = meta.request_id.to_string();
        let denied = |kind: ApiErrorKind| ApiError::new(kind).for_request(&request_id);

        if needs_enroll && !terminal.can_enroll {
            self.metrics.admission_refused("forbidden");
            self.deny(&terminal, &request_id, "TERMINAL_FORBIDDEN")
                .await;

            return Err(denied(ApiErrorKind::TerminalForbidden));
        }

        if let Err(kind) = self
            .replay
            .check(terminal.id, &meta.nonce, meta.timestamp, (self.clock)())
            .await
        {
            self.metrics.admission_refused("replay");
            self.deny(&terminal, &request_id, &kind.code().to_uppercase())
                .await;

            return Err(denied(kind));
        }

        if let Err(error) = self.limiter.check(terminal.id, Instant::now()) {
            self.metrics.admission_refused("rate_limited");
            self.deny(&terminal, &request_id, "RATE_LIMITED").await;

            return Err(error.for_request(&request_id));
        }

        Ok((terminal, meta))
    }

    pub(crate) fn meta(headers: &HeaderMap) -> Result<RequestMeta, ApiError> {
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

    pub(crate) fn audit(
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

    /// Gives the event its server-side id and latency. The id is `<server uuid>:<kind>` plus
    /// `stage` when one request leaves several events of a kind. The UUID is minted here,
    /// never taken from the terminal: the stream drops a second event with the same id, and a
    /// terminal that repeats its `X-Request-Id` must not be able to make the gateway lose the
    /// audit trail of the repeat. The terminal's request id stays in the event envelope for
    /// correlation.
    fn stamp(
        mut event: AuditEvent,
        started: Instant,
        stage: Option<&str>,
    ) -> (String, AuditEvent) {
        event.latency_ms = u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX);

        let server_id = Uuid::new_v4();
        let kind = EventKind::try_from(event.kind)
            .map_or("unspecified", |kind| kind.as_str_name())
            .trim_start_matches("EVENT_KIND_")
            .to_ascii_lowercase();
        let event_id = match stage {
            Some(stage) => format!("{server_id}:{kind}:{stage}"),
            None => format!("{server_id}:{kind}"),
        };

        (event_id, event)
    }

    /// Publishes an audit event and waits until JetStream has stored it. The retry inside this
    /// call reuses the id, so a lost acknowledgement never writes the event twice.
    async fn publish_audit(
        &self,
        event_id: &str,
        event: &AuditEvent,
    ) -> Result<(), MessagingError> {
        let mut attempt = 1;

        loop {
            match self
                .bus
                .emit_acked(&Subject::AUDIT_EVENT, event_id, event)
                .await
            {
                Ok(()) => return Ok(()),
                Err(error) if attempt < AUDIT_ATTEMPTS => {
                    tracing::warn!(%error, event_id, attempt, "audit event not acknowledged; retrying");

                    attempt += 1;
                }
                Err(error) => {
                    self.metrics.audit_publish_failed();

                    return Err(error);
                }
            }
        }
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
        let (event_id, event) = Self::stamp(event, started, stage);

        self.publish_audit(&event_id, &event)
            .await
            .map_err(|error| {
                tracing::error!(%error, "audit event could not be stored; the operation is refused");

                ApiErrorKind::TemporarilyUnavailable
            })
    }

    /// For events written after something irrevocable has already happened (an enrollment, a
    /// payment answer): the answer goes out whatever happens to the event. One that the stream
    /// does not acknowledge is handed to the audit outbox, which delivers it later under the
    /// same id; only when the outbox cannot take it either is the event lost, and that is an
    /// error in the log, never silence.
    ///
    /// This is a retry buffer, not a transactional outbox. Covered: the acknowledged publish
    /// failed twice and the outbox bucket accepted the event. Not covered: a NATS outage that
    /// also fails the stash, and a gateway crash between the action and the stash (both lose
    /// the event; the first is logged, the second cannot be).
    pub(crate) async fn audit_durable(
        &self,
        event: AuditEvent,
        started: Instant,
        stage: Option<&str>,
    ) {
        let (event_id, event) = Self::stamp(event, started, stage);

        let Err(error) = self.publish_audit(&event_id, &event).await else {
            return;
        };

        match self.audit_outbox.stash(&event_id, &event).await {
            Ok(()) => {
                tracing::warn!(%error, event_id, "audit event not acknowledged; kept in the outbox for delivery");
            }
            Err(outbox_error) => {
                tracing::error!(
                    %error,
                    %outbox_error,
                    event_id,
                    "audit event could not be stored and could not be kept in the outbox; it is lost"
                );
            }
        }
    }

    /// For refusals (`ACCESS_DENIED`): a failure is logged as an error, never swallowed
    /// silently, and the refusal still goes out. These events are not kept in the outbox: a
    /// flood of refused requests during an outage must not fill the space that enrollment and
    /// payment results need.
    pub(crate) async fn audit_best_effort(
        &self,
        event: AuditEvent,
        started: Instant,
        stage: Option<&str>,
    ) {
        let (event_id, event) = Self::stamp(event, started, stage);

        if let Err(error) = self.publish_audit(&event_id, &event).await {
            tracing::error!(%error, event_id, "audit event could not be stored");
        }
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

fn prost_types_timestamp(seconds: i64) -> facepay_proto::Timestamp {
    facepay_proto::Timestamp { seconds, nanos: 0 }
}
