use crate::SERVICE;
use crate::admin::error::AdminError;
use crate::admin::error::AdminErrorKind;
use crate::admin::json::ActionReasonJson;
use crate::admin::json::AdminPaymentJson;
use crate::admin::json::AdminUserJson;
use crate::admin::json::AdminVoidResultJson;
use crate::admin::json::EraseUserResultJson;
use crate::admin::json::VoidPaymentJson;
use crate::admin::service::Action;
use crate::admin::service::AdminService;
use crate::admin::service::Call;
use crate::admin::service::Target;
use facepay_messaging::MessagingError;
use facepay_proto::Subject;
use facepay_proto::facepay::common::v1::Envelope;
use facepay_proto::facepay::common::v1::Outcome;
use facepay_proto::facepay::identity::v1::EraseRequest;
use facepay_proto::facepay::identity::v1::EraseResponse;
use facepay_proto::facepay::payments::v1::DeclineReason;
use facepay_proto::facepay::payments::v1::PaymentStatus;
use facepay_proto::facepay::payments::v1::StatusRequest;
use facepay_proto::facepay::payments::v1::StatusResponse;
use facepay_proto::facepay::payments::v1::VoidRequest;
use facepay_proto::facepay::payments::v1::VoidResponse;
use facepay_proto::facepay::payments::v1::VoidResult;
use uuid::Uuid;

impl AdminService {
    /// Checks whether a pseudonymous user is active in the tenant. Audited before reading;
    /// never returns a display name or biometric data.
    #[tracing::instrument(skip_all, fields(request_id = %call.request_id, tenant_id = %call.tenant_id, user_id = %user_id))]
    pub(crate) async fn find_user(
        &self,
        call: &Call<'_>,
        user_id: Uuid,
    ) -> Result<AdminUserJson, AdminError> {
        let target = Target::user_lookup(call.tenant_id, user_id);

        self.require(Action::UserFind, call, &target).await?;

        let exists = self
            .directory
            .user_exists(call.tenant_id, user_id)
            .await
            .map_err(|error| {
                tracing::error!(%error, "admin user lookup failed");

                call.error(AdminErrorKind::TemporarilyUnavailable)
            })?;

        if !exists {
            return Err(call.error(AdminErrorKind::NotFound));
        }

        Ok(AdminUserJson {
            user_id: user_id.to_string(),
            tenant_id: call.tenant_id.to_string(),
            status: "present",
        })
    }

    /// Erases a user and all biometric templates via `identity-service` over NATS. Audited
    /// before acting (fail closed) and durably after.
    #[tracing::instrument(skip_all, fields(request_id = %call.request_id, tenant_id = %call.tenant_id, user_id = %user_id))]
    pub(crate) async fn erase_user(
        &self,
        call: &Call<'_>,
        user_id: Uuid,
        body: &[u8],
    ) -> Result<EraseUserResultJson, AdminError> {
        let Ok(note) = ActionReasonJson::parse_body(body) else {
            return Err(self.invalid(call).await);
        };
        let target = Target::user_erasure(call.tenant_id, user_id, note);

        self.require(Action::UserErase, call, &target).await?;

        let answer: Result<EraseResponse, MessagingError> = self
            .bus
            .call(
                &Subject::ERASE,
                &EraseRequest {
                    envelope: Some(Envelope::new(&call.request_id.to_string(), SERVICE)),
                    tenant_id: call.tenant_id.to_string(),
                    user_id: user_id.to_string(),
                },
            )
            .await;

        match answer {
            Ok(response) if Outcome::try_from(response.outcome) == Ok(Outcome::Ok) => {
                self.record(Action::UserErase, "DONE", call, &target).await;

                Ok(EraseUserResultJson {
                    user_id: user_id.to_string(),
                    tenant_id: call.tenant_id.to_string(),
                    erased: true,
                    templates_revoked: response.erased_templates,
                })
            }
            Ok(response) if Outcome::try_from(response.outcome) == Ok(Outcome::Rejected) => {
                self.record(Action::UserErase, "FAILED_NOT_FOUND", call, &target)
                    .await;

                Err(call.error(AdminErrorKind::NotFound))
            }
            Ok(_) => {
                self.record(
                    Action::UserErase,
                    "FAILED_TEMPORARILY_UNAVAILABLE",
                    call,
                    &target,
                )
                .await;

                Err(call.error(AdminErrorKind::TemporarilyUnavailable))
            }
            Err(error) => {
                tracing::error!(%error, "identity-service unreachable for admin erasure");
                self.record(
                    Action::UserErase,
                    "FAILED_TEMPORARILY_UNAVAILABLE",
                    call,
                    &target,
                )
                .await;

                Err(call.error(AdminErrorKind::TemporarilyUnavailable))
            }
        }
    }

    /// Queries payment status from `payment-adapter` over NATS. Audited before querying.
    #[tracing::instrument(skip_all, fields(request_id = %call.request_id, tenant_id = %call.tenant_id, payment_id = %payment_id))]
    pub(crate) async fn payment_status(
        &self,
        call: &Call<'_>,
        payment_id: Uuid,
        terminal_id: Option<Uuid>,
    ) -> Result<AdminPaymentJson, AdminError> {
        let target = Target::payment(call.tenant_id, payment_id, None);

        self.require(Action::PaymentStatus, call, &target).await?;

        let response: StatusResponse = self
            .payment_bus
            .call(
                &Subject::PAYMENT_STATUS,
                &StatusRequest {
                    envelope: Some(Envelope::new(&call.request_id.to_string(), SERVICE)),
                    tenant_id: call.tenant_id.to_string(),
                    terminal_id: terminal_id.map(|id| id.to_string()).unwrap_or_default(),
                    payment_id: payment_id.to_string(),
                    idempotency_key: String::new(),
                },
            )
            .await
            .map_err(|error| {
                tracing::error!(%error, "payment-adapter unreachable for admin status");

                call.error(AdminErrorKind::TemporarilyUnavailable)
            })?;

        match Outcome::try_from(response.outcome) {
            Ok(Outcome::Ok) => {
                let resolved_id = if response.payment_id.is_empty() {
                    payment_id.to_string()
                } else {
                    response.payment_id
                };
                let processor_reference = (!response.processor_reference.is_empty())
                    .then_some(response.processor_reference);

                Ok(AdminPaymentJson {
                    payment_id: resolved_id,
                    tenant_id: call.tenant_id.to_string(),
                    status: payment_status_name(response.status),
                    amount_minor: 0,
                    currency: String::new(),
                    reason: decline_reason_name(response.reason),
                    processor_reference,
                })
            }
            Ok(Outcome::Rejected) => Err(call.error(AdminErrorKind::NotFound)),
            _ => Err(call.error(AdminErrorKind::TemporarilyUnavailable)),
        }
    }

    /// Requests a payment void from `payment-adapter` over NATS. Audited before acting (fail
    /// closed) and durably after.
    #[tracing::instrument(skip_all, fields(request_id = %call.request_id, tenant_id = %call.tenant_id, payment_id = %payment_id))]
    pub(crate) async fn void_payment(
        &self,
        call: &Call<'_>,
        payment_id: Uuid,
        body: &[u8],
    ) -> Result<AdminVoidResultJson, AdminError> {
        let Ok((note, terminal_id)) = VoidPaymentJson::parse_body(body) else {
            return Err(self.invalid(call).await);
        };
        let target = Target::payment(call.tenant_id, payment_id, note);

        self.require(Action::PaymentVoid, call, &target).await?;

        let answer: Result<VoidResponse, MessagingError> = self
            .payment_bus
            .call(
                &Subject::PAYMENT_VOID,
                &VoidRequest {
                    envelope: Some(Envelope::new(&call.request_id.to_string(), SERVICE)),
                    tenant_id: call.tenant_id.to_string(),
                    terminal_id: terminal_id.map(|id| id.to_string()).unwrap_or_default(),
                    payment_id: payment_id.to_string(),
                },
            )
            .await;

        match answer {
            Ok(response) if Outcome::try_from(response.outcome) == Ok(Outcome::Ok) => {
                let (status, reason, step) = void_outcome(response.result);

                self.record(Action::PaymentVoid, step, call, &target).await;

                Ok(AdminVoidResultJson {
                    payment_id: payment_id.to_string(),
                    tenant_id: call.tenant_id.to_string(),
                    status,
                    reason,
                })
            }
            Ok(response) if Outcome::try_from(response.outcome) == Ok(Outcome::Rejected) => {
                self.record(Action::PaymentVoid, "FAILED_NOT_FOUND", call, &target)
                    .await;

                Err(call.error(AdminErrorKind::NotFound))
            }
            Ok(_) => {
                self.record(
                    Action::PaymentVoid,
                    "FAILED_TEMPORARILY_UNAVAILABLE",
                    call,
                    &target,
                )
                .await;

                Err(call.error(AdminErrorKind::TemporarilyUnavailable))
            }
            Err(error) => {
                tracing::error!(%error, "payment-adapter unreachable for admin void");
                self.record(
                    Action::PaymentVoid,
                    "FAILED_TEMPORARILY_UNAVAILABLE",
                    call,
                    &target,
                )
                .await;

                Err(call.error(AdminErrorKind::TemporarilyUnavailable))
            }
        }
    }
}

fn payment_status_name(status: i32) -> &'static str {
    match PaymentStatus::try_from(status) {
        Ok(PaymentStatus::Approved) => "approved",
        Ok(PaymentStatus::Declined) => "declined",
        Ok(PaymentStatus::Voided) => "voided",
        Ok(PaymentStatus::VoidUnknown) => "void_unknown",
        Ok(PaymentStatus::Unknown | PaymentStatus::Unspecified) | Err(_) => "unknown",
    }
}

fn decline_reason_name(reason: i32) -> Option<&'static str> {
    match DeclineReason::try_from(reason) {
        Ok(DeclineReason::InsufficientFunds) => Some("insufficient_funds"),
        Ok(DeclineReason::NotPermitted) => Some("not_permitted"),
        Ok(DeclineReason::LimitExceeded) => Some("limit_exceeded"),
        Ok(DeclineReason::ProcessorUnavailable) => Some("processor_unavailable"),
        Ok(DeclineReason::InvalidRequest) => Some("invalid_request"),
        Ok(DeclineReason::IdempotencyConflict) => Some("idempotency_conflict"),
        Ok(DeclineReason::Unspecified) | Err(_) => None,
    }
}

fn void_outcome(result: i32) -> (&'static str, Option<&'static str>, &'static str) {
    match VoidResult::try_from(result) {
        Ok(VoidResult::Voided) => ("voided", None, "DONE"),
        Ok(VoidResult::VoidFailed) => ("void_failed", Some("void_failed"), "FAILED_VOID_FAILED"),
        Ok(VoidResult::Unknown | VoidResult::Unspecified) | Err(_) => {
            ("unknown", None, "FAILED_UNKNOWN")
        }
    }
}
