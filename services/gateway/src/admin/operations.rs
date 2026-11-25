use crate::SERVICE;
use crate::admin::error::AdminError;
use crate::admin::error::AdminErrorKind;
use crate::admin::json::ActionReasonJson;
use crate::admin::json::AdminPaymentJson;
use crate::admin::json::AdminUserJson;
use crate::admin::json::AdminVoidResultJson;
use crate::admin::json::EraseUserResultJson;
use crate::admin::json::VoidPaymentJson;
use crate::admin::service::AdminService;
use crate::admin::service::Call;
use crate::admin::service::Target;
use crate::shared::ADMIN_STEP_DONE;
use crate::shared::ADMIN_STEP_FAILED_NOT_FOUND;
use crate::shared::ADMIN_STEP_FAILED_TEMPORARILY_UNAVAILABLE;
use crate::shared::ADMIN_STEP_FAILED_UNKNOWN;
use crate::shared::ADMIN_STEP_FAILED_VOID_FAILED;
use crate::shared::PAYMENT_STATUS_UNKNOWN;
use crate::shared::PAYMENT_STATUS_VOID_FAILED;
use crate::shared::PAYMENT_STATUS_VOIDED;
use crate::shared::decline_reason_name;
use crate::shared::elapsed_ms;
use crate::shared::payment_status_name;
use facepay_messaging::MessagingError;
use facepay_proto::Subject;
use facepay_proto::facepay::audit::v1::EventKind;
use facepay_proto::facepay::common::v1::Envelope;
use facepay_proto::facepay::common::v1::Outcome;
use facepay_proto::facepay::identity::v1::EraseRequest;
use facepay_proto::facepay::identity::v1::EraseResponse;
use facepay_proto::facepay::payments::v1::StatusRequest;
use facepay_proto::facepay::payments::v1::StatusResponse;
use facepay_proto::facepay::payments::v1::VoidRequest;
use facepay_proto::facepay::payments::v1::VoidResponse;
use facepay_proto::facepay::payments::v1::VoidResult;
use facepay_store::StatusChange;
use uuid::Uuid;

/// An action an operator can ask for. Its name is the first word of the audit reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Action {
    Register,
    List,
    Show,
    Change(StatusChange),
    UserFind,
    UserErase,
    PaymentStatus,
    PaymentVoid,
}

impl Action {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Register => "TERMINAL_REGISTER",
            Self::List => "TERMINAL_LIST",
            Self::Show => "TERMINAL_SHOW",
            Self::Change(StatusChange::Block) => "TERMINAL_BLOCK",
            Self::Change(StatusChange::Unblock) => "TERMINAL_UNBLOCK",
            Self::Change(StatusChange::Revoke) => "TERMINAL_REVOKE",
            Self::UserFind => "USER_FIND",
            Self::UserErase => "ADMIN_USER_ERASE",
            Self::PaymentStatus => "PAYMENT_STATUS",
            Self::PaymentVoid => "ADMIN_PAYMENT_VOID",
        }
    }

    pub(super) fn event_kind(self) -> EventKind {
        match self {
            Self::Register | Self::List | Self::Show | Self::Change(_) | Self::UserFind => {
                EventKind::TerminalAdmin
            }
            Self::UserErase => EventKind::Erasure,
            Self::PaymentStatus | Self::PaymentVoid => EventKind::Payment,
        }
    }
}

impl AdminService {
    /// Checks whether a pseudonymous user is active in the tenant. Audited before reading;
    /// never returns a display name or biometric data.
    #[tracing::instrument(
        skip_all,
        fields(
            request_id = %call.request_id,
            operator_id = %call.operator,
            tenant_id = %call.tenant_id,
            user_id = %user_id,
        )
    )]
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
            Self::log_outcome(call, Action::UserFind, "not_found", true);

            return Err(call.error(AdminErrorKind::NotFound));
        }

        Self::log_outcome(call, Action::UserFind, "present", false);

        Ok(AdminUserJson {
            user_id: user_id.to_string(),
            tenant_id: call.tenant_id.to_string(),
            status: "present",
        })
    }

    /// Erases a user and all biometric templates via `identity-service` over NATS. Audited
    /// before acting (fail closed) and durably after.
    #[tracing::instrument(
        skip_all,
        fields(
            request_id = %call.request_id,
            operator_id = %call.operator,
            tenant_id = %call.tenant_id,
            user_id = %user_id,
        )
    )]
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
                self.record(Action::UserErase, ADMIN_STEP_DONE, call, &target)
                    .await;
                Self::log_outcome(call, Action::UserErase, "done", false);

                Ok(EraseUserResultJson {
                    user_id: user_id.to_string(),
                    tenant_id: call.tenant_id.to_string(),
                    erased: true,
                    templates_revoked: response.erased_templates,
                })
            }
            Ok(response) if Outcome::try_from(response.outcome) == Ok(Outcome::Rejected) => {
                self.record(
                    Action::UserErase,
                    ADMIN_STEP_FAILED_NOT_FOUND,
                    call,
                    &target,
                )
                .await;
                Self::log_outcome(call, Action::UserErase, "not_found", true);

                Err(call.error(AdminErrorKind::NotFound))
            }
            Ok(_) => {
                self.record(
                    Action::UserErase,
                    ADMIN_STEP_FAILED_TEMPORARILY_UNAVAILABLE,
                    call,
                    &target,
                )
                .await;
                Self::log_outcome(call, Action::UserErase, "unavailable", true);

                Err(call.error(AdminErrorKind::TemporarilyUnavailable))
            }
            Err(error) => {
                tracing::error!(%error, "identity-service unreachable for admin erasure");
                self.record(
                    Action::UserErase,
                    ADMIN_STEP_FAILED_TEMPORARILY_UNAVAILABLE,
                    call,
                    &target,
                )
                .await;
                Self::log_outcome(call, Action::UserErase, "unavailable", true);

                Err(call.error(AdminErrorKind::TemporarilyUnavailable))
            }
        }
    }

    /// Queries payment status from `payment-adapter` over NATS. Audited before querying.
    #[tracing::instrument(
        skip_all,
        fields(
            request_id = %call.request_id,
            operator_id = %call.operator,
            tenant_id = %call.tenant_id,
            payment_id = %payment_id,
        )
    )]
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
                Self::log_outcome(call, Action::PaymentStatus, "unavailable", true);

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
                let status = payment_status_name(response.status);

                Self::log_outcome(call, Action::PaymentStatus, status, false);

                Ok(AdminPaymentJson {
                    payment_id: resolved_id,
                    tenant_id: call.tenant_id.to_string(),
                    status,
                    amount_minor: response.amount_minor,
                    currency: response.currency,
                    reason: decline_reason_name(response.reason),
                    processor_reference,
                })
            }
            Ok(Outcome::Rejected) => {
                Self::log_outcome(call, Action::PaymentStatus, "not_found", true);

                Err(call.error(AdminErrorKind::NotFound))
            }
            _ => {
                Self::log_outcome(call, Action::PaymentStatus, "unavailable", true);

                Err(call.error(AdminErrorKind::TemporarilyUnavailable))
            }
        }
    }

    /// Requests a payment void from `payment-adapter` over NATS. Audited before acting (fail
    /// closed) and durably after.
    #[tracing::instrument(
        skip_all,
        fields(
            request_id = %call.request_id,
            operator_id = %call.operator,
            tenant_id = %call.tenant_id,
            payment_id = %payment_id,
        )
    )]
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
                Self::log_outcome(
                    call,
                    Action::PaymentVoid,
                    status,
                    status != PAYMENT_STATUS_VOIDED,
                );

                Ok(AdminVoidResultJson {
                    payment_id: payment_id.to_string(),
                    tenant_id: call.tenant_id.to_string(),
                    status,
                    reason,
                })
            }
            Ok(response) if Outcome::try_from(response.outcome) == Ok(Outcome::Rejected) => {
                self.record(
                    Action::PaymentVoid,
                    ADMIN_STEP_FAILED_NOT_FOUND,
                    call,
                    &target,
                )
                .await;
                Self::log_outcome(call, Action::PaymentVoid, "not_found", true);

                Err(call.error(AdminErrorKind::NotFound))
            }
            Ok(_) => {
                self.record(
                    Action::PaymentVoid,
                    ADMIN_STEP_FAILED_TEMPORARILY_UNAVAILABLE,
                    call,
                    &target,
                )
                .await;
                Self::log_outcome(call, Action::PaymentVoid, "unavailable", true);

                Err(call.error(AdminErrorKind::TemporarilyUnavailable))
            }
            Err(error) => {
                tracing::error!(%error, "payment-adapter unreachable for admin void");
                self.record(
                    Action::PaymentVoid,
                    ADMIN_STEP_FAILED_TEMPORARILY_UNAVAILABLE,
                    call,
                    &target,
                )
                .await;
                Self::log_outcome(call, Action::PaymentVoid, "unavailable", true);

                Err(call.error(AdminErrorKind::TemporarilyUnavailable))
            }
        }
    }

    pub(super) fn log_outcome(
        call: &Call<'_>,
        action: Action,
        outcome: &str,
        warn: bool,
    ) {
        let elapsed = elapsed_ms(call.started);

        if warn {
            tracing::warn!(
                request_id = %call.request_id,
                operator_id = %call.operator,
                tenant_id = %call.tenant_id,
                action = action.name(),
                outcome,
                elapsed_ms = elapsed,
                "admin operation finished with failure"
            );
        } else {
            tracing::info!(
                request_id = %call.request_id,
                operator_id = %call.operator,
                tenant_id = %call.tenant_id,
                action = action.name(),
                outcome,
                elapsed_ms = elapsed,
                "admin operation completed"
            );
        }
    }
}

fn void_outcome(result: i32) -> (&'static str, Option<&'static str>, &'static str) {
    match VoidResult::try_from(result) {
        Ok(VoidResult::Voided) => (PAYMENT_STATUS_VOIDED, None, ADMIN_STEP_DONE),
        Ok(VoidResult::VoidFailed) => (
            PAYMENT_STATUS_VOID_FAILED,
            Some(PAYMENT_STATUS_VOID_FAILED),
            ADMIN_STEP_FAILED_VOID_FAILED,
        ),
        Ok(VoidResult::Unknown | VoidResult::Unspecified) | Err(_) => {
            (PAYMENT_STATUS_UNKNOWN, None, ADMIN_STEP_FAILED_UNKNOWN)
        }
    }
}
