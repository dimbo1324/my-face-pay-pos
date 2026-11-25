use crate::SERVICE;
use crate::bank::error::BankError;
use crate::bank::error::BankErrorKind;
use crate::bank::json::EnrolledJson;
use crate::bank::json::EnrollmentRequestJson;
use crate::bank::json::ValidEnrollment;
use crate::bank::service::BankService;
use crate::bank::service::Enrolled;
use crate::idempotency::Claim;
use crate::idempotency::EnrollmentLedger;
use crate::idempotency::IN_PROGRESS_RETRY_SECONDS;
use crate::operator_id::OperatorId;
use crate::problem::ApiErrorKind;
use crate::shared::HEADER_IDEMPOTENCY_KEY;
use crate::shared::header_str;
use axum::http::HeaderMap;
use facepay_proto::Subject;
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
use serde::Deserialize;
use serde::Serialize;
use std::time::Instant;
use uuid::Uuid;

const STATUS_ENROLLED: &str = "enrolled";

/// What a bank customer reference is linked with: the reference and the consent given for it.
struct Link<'a> {
    customer_ref: &'a str,
    consent: &'a facepay_store::Consent,
}

/// The completed bank enrollment answer stored inside [`crate::idempotency::StoredEnrollment`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct BankStoredAnswer {
    pub(super) customer_ref: String,
    pub(super) user_id: String,
}

impl BankService {
    pub(super) async fn enroll_admitted(
        &self,
        request_id: &str,
        headers: &HeaderMap,
        operator: Option<&OperatorId>,
        body: &[u8],
    ) -> Result<Enrolled, BankError> {
        let fail = |kind: BankErrorKind| BankError::new(kind).for_request(request_id);
        let key = header_str(headers, HEADER_IDEMPOTENCY_KEY)
            .and_then(|value| Uuid::parse_str(value).ok())
            .ok_or_else(|| fail(BankErrorKind::InvalidRequest))?;
        let request: EnrollmentRequestJson =
            serde_json::from_slice(body).map_err(|_| fail(BankErrorKind::InvalidRequest))?;
        let now = (self.clock)();
        let enrollment = request
            .validate(self.settings.max_photo_bytes, now)
            .map_err(fail)?;
        let digest = self.digest_of(&enrollment).map_err(fail)?;
        let scope = EnrollmentLedger::bank_scope(self.settings.tenant_id, key);
        let in_progress =
            || fail(BankErrorKind::TemporarilyUnavailable).retry_after(IN_PROGRESS_RETRY_SECONDS);

        let reservation = match self
            .enrollments
            .claim_entry::<BankStoredAnswer, _>(scope, digest, now, |stored| {
                enrollment.matches_digest(&self.digest_key, stored)
            })
            .await
            .map_err(|kind| fail(Self::map_idempotency_error(kind)))?
        {
            Claim::Owned(reservation) => reservation,
            Claim::InProgress => {
                tracing::info!(
                    request_id = %request_id,
                    tenant_id = %self.settings.tenant_id,
                    "first bank enrollment with this idempotency key is still in progress"
                );

                return Err(in_progress());
            }
            Claim::Answered(reservation, stored) => {
                let current = self.lookup(&enrollment.customer_ref).await.map_err(fail)?;

                if current.is_some_and(|record| {
                    !record.user_erased && record.user_id.to_string() == stored.user_id
                }) {
                    return Ok(Enrolled {
                        body: EnrolledJson {
                            user_id: stored.user_id,
                            status: STATUS_ENROLLED,
                        },
                        replayed: true,
                    });
                }

                tracing::info!(
                    request_id = %request_id,
                    tenant_id = %self.settings.tenant_id,
                    "idempotent bank answer is stale; the request is processed afresh"
                );

                match self
                    .enrollments
                    .take_over::<BankStoredAnswer>(reservation, now)
                    .await
                    .map_err(|kind| fail(Self::map_idempotency_error(kind)))?
                {
                    Claim::Owned(reservation) => reservation,
                    Claim::InProgress | Claim::Answered(..) => return Err(in_progress()),
                }
            }
        };

        match self.enroll_reserved(request_id, enrollment, operator).await {
            Ok(answer) => {
                self.enrollments.complete(reservation, &answer).await;

                Ok(Enrolled {
                    body: EnrolledJson {
                        user_id: answer.user_id,
                        status: STATUS_ENROLLED,
                    },
                    replayed: false,
                })
            }
            Err(kind) => {
                self.enrollments.release(reservation).await;

                Err(fail(kind))
            }
        }
    }

    async fn enroll_reserved(
        &self,
        request_id: &str,
        enrollment: ValidEnrollment,
        operator: Option<&OperatorId>,
    ) -> Result<BankStoredAnswer, BankErrorKind> {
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

        Ok(BankStoredAnswer {
            customer_ref,
            user_id: user_id.to_string(),
        })
    }

    fn map_idempotency_error(kind: ApiErrorKind) -> BankErrorKind {
        match kind {
            ApiErrorKind::IdempotencyKeyReused => BankErrorKind::IdempotencyKeyReused,
            _ => BankErrorKind::TemporarilyUnavailable,
        }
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

    pub(super) fn decision_of(kind: BankErrorKind) -> Decision {
        match kind {
            BankErrorKind::Liveness => Decision::LivenessFailed,
            BankErrorKind::Quality => Decision::QualityRejected,
            BankErrorKind::FaceAlreadyEnrolled => Decision::Ambiguous,
            _ => Decision::Unspecified,
        }
    }
}
