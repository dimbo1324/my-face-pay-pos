use crate::SERVICE;
use crate::api::EnrollmentRequestJson;
use crate::api::EnrollmentResponseJson;
use crate::api::FaceEvidence;
use crate::api::IdentificationRequestJson;
use crate::api::IdentificationResponseJson;
use crate::api::PersonJson;
use crate::api::decision_name;
use crate::decision::DECISION_VALIDITY_SECONDS;
use crate::idempotency::Claim;
use crate::idempotency::EnrollmentLedger;
use crate::idempotency::IN_PROGRESS_RETRY_SECONDS;
use crate::problem::ApiError;
use crate::problem::ApiErrorKind;
use crate::service::ClientCertFingerprint;
use crate::service::EnrollmentOutcome;
use crate::service::GatewayService;
use crate::service::RequestMeta;
use crate::shared::AUDIT_REASON_USER_NOT_CREATED_BY_TERMINAL;
use crate::shared::HEADER_IDEMPOTENCY_KEY;
use crate::shared::elapsed_ms;
use crate::shared::format_unix_rfc3339;
use crate::shared::header_str;
use axum::http::HeaderMap;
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
use facepay_store::TerminalRecord;
use std::time::Instant;
use uuid::Uuid;

/// Who is being enrolled, as the terminal described them.
struct Candidate {
    user_id: Option<Uuid>,
    display_name: String,
    quality: QualityReport,
}

impl GatewayService {
    /// 1:N identification of the person in front of an already admitted terminal.
    #[tracing::instrument(
        skip_all,
        fields(
            request_id = %meta.request_id,
            terminal_id = %terminal.id,
            tenant_id = %terminal.tenant_id,
        )
    )]
    pub(crate) async fn identify_admitted(
        &self,
        terminal: TerminalRecord,
        meta: RequestMeta,
        body: &[u8],
    ) -> Result<IdentificationResponseJson, ApiError> {
        let started = Instant::now();
        let request_id = meta.request_id.to_string();
        let fail = |kind: ApiErrorKind| ApiError::new(kind).for_request(&request_id);
        let request: IdentificationRequestJson =
            serde_json::from_slice(body).map_err(|_| fail(ApiErrorKind::InvalidRequest))?;
        let Some(evidence) = FaceEvidence::parse(
            &request.crop,
            &request.quality,
            &request.liveness,
            request.context.as_ref(),
        ) else {
            return Err(fail(ApiErrorKind::InvalidRequest));
        };

        let extracted = self.extract(&request_id, evidence).await.map_err(fail)?;
        let mut audit = self.audit(&terminal, &request_id, EventKind::Identification);

        audit.liveness = extracted.liveness.as_ref().map_or(0, |l| l.verdict);
        audit.model.clone_from(&extracted.model);

        if extracted.outcome != Outcome::Ok as i32 {
            let decision = Self::refusal(&extracted)
                .ok_or_else(|| fail(ApiErrorKind::TemporarilyUnavailable))?;
            let decision_label = decision_name(decision);

            audit.decision = decision as i32;
            self.audit_required(audit, started).await.map_err(fail)?;
            self.metrics.identified(decision_label);
            Self::log_identify(&terminal, &request_id, decision_label, started);

            return Ok(IdentificationResponseJson {
                request_id,
                decision: decision_label,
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
        let decision_label = decision_name(decision);

        self.metrics.identified(decision_label);
        Self::log_identify(&terminal, &request_id, decision_label, started);

        Ok(IdentificationResponseJson {
            request_id,
            decision: decision_label,
            person,
            decision_expires_at,
        })
    }

    fn log_identify(
        terminal: &TerminalRecord,
        request_id: &str,
        decision: &str,
        started: Instant,
    ) {
        tracing::info!(
            request_id = %request_id,
            terminal_id = %terminal.id,
            tenant_id = %terminal.tenant_id,
            action = "identify",
            decision,
            elapsed_ms = elapsed_ms(started),
            "identification completed"
        );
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

        Ok(format_unix_rfc3339(now + DECISION_VALIDITY_SECONDS).unwrap_or_default())
    }

    /// Registers a face for an already admitted terminal with `enroll` permission. A retry with
    /// the same `Idempotency-Key` and the same body gets the first answer; the same key with
    /// another body is refused.
    #[tracing::instrument(
        skip_all,
        fields(
            request_id = %meta.request_id,
            terminal_id = %terminal.id,
            tenant_id = %terminal.tenant_id,
        )
    )]
    pub(crate) async fn enroll_admitted(
        &self,
        terminal: TerminalRecord,
        meta: RequestMeta,
        headers: &HeaderMap,
        body: &[u8],
    ) -> Result<EnrollmentOutcome, ApiError> {
        let started = Instant::now();
        let request_id = meta.request_id.to_string();
        let fail = |kind: ApiErrorKind| ApiError::new(kind).for_request(&request_id);
        let key = header_str(headers, HEADER_IDEMPOTENCY_KEY)
            .and_then(|value| Uuid::parse_str(value).ok())
            .ok_or_else(|| fail(ApiErrorKind::InvalidRequest))?;
        let scope = EnrollmentLedger::scope(&terminal, key);
        let now = (self.clock)();

        let reservation = match self
            .enrollments
            .claim(scope, body, now)
            .await
            .map_err(fail)?
        {
            Claim::Owned(reservation) => reservation,
            Claim::InProgress => {
                tracing::info!("the first request with this idempotency key is still at work");

                return Err(fail(ApiErrorKind::TemporarilyUnavailable)
                    .retry_after(IN_PROGRESS_RETRY_SECONDS));
            }
            Claim::Answered(reservation, first) => {
                if self.still_enrolled(&terminal, &first).await.map_err(fail)? {
                    tracing::info!(
                        request_id = %request_id,
                        terminal_id = %terminal.id,
                        tenant_id = %terminal.tenant_id,
                        action = "enroll",
                        outcome = "replayed",
                        elapsed_ms = elapsed_ms(started),
                        "enrollment replayed"
                    );

                    return Ok(EnrollmentOutcome {
                        body: first,
                        replayed: true,
                    });
                }

                tracing::info!("idempotent answer is stale; the request is processed afresh");

                match self
                    .enrollments
                    .take_over::<EnrollmentResponseJson>(reservation, now)
                    .await
                    .map_err(fail)?
                {
                    Claim::Owned(reservation) => reservation,
                    Claim::InProgress | Claim::Answered(..) => {
                        return Err(fail(ApiErrorKind::TemporarilyUnavailable)
                            .retry_after(IN_PROGRESS_RETRY_SECONDS));
                    }
                }
            }
        };

        match self
            .enroll_reserved(&terminal, &request_id, body, started)
            .await
        {
            Ok(response) => {
                self.enrollments.complete(reservation, &response).await;

                tracing::info!(
                    request_id = %request_id,
                    terminal_id = %terminal.id,
                    tenant_id = %terminal.tenant_id,
                    action = "enroll",
                    outcome = if response.accepted { "accepted" } else { "refused" },
                    elapsed_ms = elapsed_ms(started),
                    "enrollment completed"
                );

                Ok(EnrollmentOutcome {
                    body: response,
                    replayed: false,
                })
            }
            Err(error) => {
                self.enrollments.release(reservation).await;

                Err(error)
            }
        }
    }

    /// The enrollment itself, under an idempotency key this request holds. Every error leaves
    /// no enrollment behind that the terminal was not told about, so the key is released.
    async fn enroll_reserved(
        &self,
        terminal: &TerminalRecord,
        request_id: &str,
        body: &[u8],
        started: Instant,
    ) -> Result<EnrollmentResponseJson, ApiError> {
        let fail = |kind: ApiErrorKind| ApiError::new(kind).for_request(request_id);
        let request: EnrollmentRequestJson =
            serde_json::from_slice(body).map_err(|_| fail(ApiErrorKind::InvalidRequest))?;
        let user_id = match request.user_id.as_deref() {
            Some(id) => Some(Uuid::parse_str(id).map_err(|_| fail(ApiErrorKind::InvalidRequest))?),
            None => None,
        };
        let display_name = request
            .checked_display_name()
            .ok_or_else(|| fail(ApiErrorKind::InvalidRequest))?;
        let consent = match &request.consent {
            Some(consent) => Some(
                consent
                    .validate((self.clock)())
                    .ok_or_else(|| fail(ApiErrorKind::InvalidRequest))?,
            ),
            None if self.require_enrollment_consent => {
                tracing::info!("enrollment refused: the customer's consent is missing");

                return Err(fail(ApiErrorKind::ConsentRequired));
            }
            None => None,
        };

        if let Some(user) = user_id {
            self.require_creator(terminal, user, request_id).await?;
        }

        let Some(evidence) = FaceEvidence::parse(
            &request.crop,
            &request.quality,
            &request.liveness,
            request.context.as_ref(),
        ) else {
            return Err(fail(ApiErrorKind::InvalidRequest));
        };
        let quality = evidence.quality;
        let extracted = self.extract(request_id, evidence).await.map_err(fail)?;
        let mut audit = self.audit(terminal, request_id, EventKind::Enrollment);

        audit.liveness = extracted.liveness.as_ref().map_or(0, |l| l.verdict);
        audit.model.clone_from(&extracted.model);

        if let Some(consent) = &consent {
            audit.reason = consent.audit_reason();
        }

        let response = if extracted.outcome == Outcome::Ok as i32 {
            let candidate = Candidate {
                user_id,
                display_name,
                quality,
            };

            self.enroll_extracted(terminal, extracted, candidate, &mut audit)
                .await
                .map_err(fail)?
        } else {
            let refusal = Self::refusal(&extracted)
                .ok_or_else(|| fail(ApiErrorKind::TemporarilyUnavailable))?;

            audit.decision = refusal as i32;

            EnrollmentResponseJson {
                request_id: request_id.to_owned(),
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

        Ok(response)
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

        Ok(EnrollmentResponseJson::from_proto(&request_id, &enrolled))
    }

    /// Erases a user and every template; needs the `enroll` permission.
    #[tracing::instrument(
        skip_all,
        fields(
            request_id = tracing::field::Empty,
            terminal_id = tracing::field::Empty,
            tenant_id = tracing::field::Empty,
        )
    )]
    pub(crate) async fn erase(
        &self,
        fingerprint: Option<&ClientCertFingerprint>,
        headers: &HeaderMap,
        user_id: &str,
    ) -> Result<(), ApiError> {
        let started = Instant::now();
        let (terminal, meta) = self.admit(fingerprint, headers, true).await?;
        let request_id = meta.request_id.to_string();
        let span = tracing::Span::current();

        span.record("request_id", request_id.as_str());
        span.record("terminal_id", tracing::field::display(terminal.id));
        span.record("tenant_id", tracing::field::display(terminal.tenant_id));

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

        tracing::info!(
            request_id = %request_id,
            terminal_id = %terminal.id,
            tenant_id = %terminal.tenant_id,
            action = "erase",
            outcome = "erased",
            elapsed_ms = elapsed_ms(started),
            "user erased"
        );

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

        self.deny(
            terminal,
            request_id,
            AUDIT_REASON_USER_NOT_CREATED_BY_TERMINAL,
        )
        .await;

        Err(ApiError::new(ApiErrorKind::TerminalForbidden).for_request(request_id))
    }

    async fn extract(
        &self,
        request_id: &str,
        evidence: FaceEvidence,
    ) -> Result<ExtractResponse, ApiErrorKind> {
        self.bus
            .call(
                &Subject::EXTRACT,
                &ExtractRequest {
                    envelope: Some(Envelope::new(request_id, SERVICE)),
                    crop: Some(evidence.crop),
                    terminal_quality: Some(evidence.quality),
                    terminal_liveness: Some(evidence.liveness),
                    context: evidence.context,
                    frames: Vec::new(),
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
}
