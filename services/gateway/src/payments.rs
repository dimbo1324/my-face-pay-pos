//! `POST /api/v1/payments` and `POST /api/v1/payments/{paymentId}/void`
//! (`docs/architecture/payments.md`).
//!
//! The payer is never taken from the request: it is the user of an identification decision
//! this terminal obtained, that is at most 120 s old and that no other payment has spent.
//! The amount and the currency come from the terminal. Anything the gateway cannot prove is
//! reported as `unknown` or `declined`, never as `approved`.

use crate::SERVICE;
use crate::decision::Attempt;
use crate::decision::Refusal;
use crate::decision::Standing;
use crate::decision::Terms;
use crate::problem::ApiError;
use crate::problem::ApiErrorKind;
use crate::service::ClientCertFingerprint;
use crate::service::GatewayService;
use axum::http::HeaderMap;
use facepay_messaging::MessagingError;
use facepay_proto::Subject;
use facepay_proto::facepay::audit::v1::AuditEvent;
use facepay_proto::facepay::audit::v1::EventKind;
use facepay_proto::facepay::common::v1::Envelope;
use facepay_proto::facepay::common::v1::Outcome;
use facepay_proto::facepay::payments::v1::DeclineReason;
use facepay_proto::facepay::payments::v1::PaymentStatus;
use facepay_proto::facepay::payments::v1::SaleRequest;
use facepay_proto::facepay::payments::v1::SaleResponse;
use facepay_proto::facepay::payments::v1::StatusRequest;
use facepay_proto::facepay::payments::v1::StatusResponse;
use facepay_proto::facepay::payments::v1::VoidRequest;
use facepay_proto::facepay::payments::v1::VoidResponse;
use facepay_proto::facepay::payments::v1::VoidResult;
use facepay_store::TerminalRecord;
use serde::Deserialize;
use serde::Serialize;
use std::sync::Arc;
use std::time::Instant;
use tracing::Instrument as _;
use uuid::Uuid;

const MAX_REFERENCE_CHARS: usize = 64;

const CURRENCIES: [&str; 2] = ["UYU", "USD"];

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct PaymentRequestJson {
    identification_request_id: String,
    amount: MoneyJson,
    #[serde(default)]
    reference: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct MoneyJson {
    minor: i64,
    currency: String,
}

/// A payment request that passed every check.
struct Order {
    identification_request_id: Uuid,
    amount_minor: i64,
    currency: &'static str,
    reference: String,
}

impl PaymentRequestJson {
    fn validate(&self) -> Option<Order> {
        let reference = self.reference.as_deref().unwrap_or_default();
        let currency = CURRENCIES
            .iter()
            .find(|code| **code == self.amount.currency)?;

        if self.amount.minor <= 0
            || reference.chars().count() > MAX_REFERENCE_CHARS
            || reference.chars().any(char::is_control)
        {
            return None;
        }

        Some(Order {
            identification_request_id: Uuid::parse_str(&self.identification_request_id).ok()?,
            amount_minor: self.amount.minor,
            currency,
            reference: reference.to_owned(),
        })
    }
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PaymentResponseJson {
    pub(crate) request_id: String,
    pub(crate) status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) payment_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) reason: Option<&'static str>,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct VoidResponseJson {
    pub(crate) payment_id: String,
    pub(crate) status: &'static str,
}

/// Who is paying and how the request is tracked, for the part of a sale that runs after the
/// decision is spent.
struct Settlement {
    request_text: String,
    payer: Uuid,
    /// The sale is a retry of one already sent to the adapter, so an answer that says the
    /// request provably never arrived cannot be trusted: the first attempt may have.
    resumed: bool,
    started: Instant,
}

/// What a sale asks for, before it is authorised.
struct SaleIntent<'a> {
    identification_request_id: Uuid,
    request_id: Uuid,
    terms: Terms<'a>,
    started: Instant,
}

/// What the terminal is told about a sale, and what the audit trail records about it.
struct SaleReport {
    body: PaymentResponseJson,
    audit_reason: String,
}

impl SaleReport {
    fn new(
        request_id: &str,
        status: &'static str,
        payment_id: Option<String>,
        reason: Option<&'static str>,
    ) -> Self {
        let audit_reason = match reason {
            Some(reason) => format!("SALE_{}_{}", status.to_uppercase(), reason.to_uppercase()),
            None => format!("SALE_{}", status.to_uppercase()),
        };

        Self {
            body: PaymentResponseJson {
                request_id: request_id.to_owned(),
                status,
                payment_id,
                reason,
            },
            audit_reason,
        }
    }

    fn unknown(
        request_id: &str,
        payment_id: Option<String>,
    ) -> Self {
        Self::new(request_id, "unknown", payment_id, None)
    }

    fn unavailable(request_id: &str) -> Self {
        Self::new(request_id, "declined", None, Some("processor_unavailable"))
    }
}

/// The payment id of an answer, when it is one.
fn payment_id_of(text: &str) -> Option<String> {
    Uuid::parse_str(text).ok().map(|id| id.to_string())
}

/// The terminal's word for a decline reason. A reason the contract does not name is
/// `not_permitted`: still a decline, never an approval.
fn decline_name(reason: i32) -> &'static str {
    match DeclineReason::try_from(reason) {
        Ok(DeclineReason::InsufficientFunds) => "insufficient_funds",
        Ok(DeclineReason::LimitExceeded) => "limit_exceeded",
        Ok(DeclineReason::ProcessorUnavailable) => "processor_unavailable",
        _ => "not_permitted",
    }
}

impl GatewayService {
    /// Charges the person a recent `matched` identification of this terminal named.
    ///
    /// Audit policy: the intent is stored (acknowledged by JetStream) before the processor is
    /// asked, and the sale is refused with `temporarily_unavailable` when it cannot be, so no
    /// money moves without a trail. The result is stored after the processor answered; a
    /// failure there is logged as an error and the answer still goes out, because the payment
    /// is already irrevocable.
    ///
    /// Once the decision is spent the rest runs in a task of its own that a client disconnect
    /// cannot cancel: the result is audited and the adapter's answer is read whatever the
    /// terminal does. A task that does not finish (cancelled when the runtime shuts down; a
    /// panic aborts a release build, so only a debug build sees one here) is answered as
    /// `unknown`, never as approved.
    #[tracing::instrument(skip_all)]
    pub(crate) async fn pay(
        self: &Arc<Self>,
        fingerprint: Option<&ClientCertFingerprint>,
        headers: &HeaderMap,
        body: &[u8],
    ) -> Result<PaymentResponseJson, ApiError> {
        let started = Instant::now();
        let (terminal, meta) = self.admit(fingerprint, headers, false).await?;
        let request_id = meta.request_id;
        let request_text = request_id.to_string();
        let order = serde_json::from_slice::<PaymentRequestJson>(body)
            .ok()
            .and_then(|request| request.validate())
            .ok_or_else(|| {
                ApiError::new(ApiErrorKind::InvalidRequest).for_request(&request_text)
            })?;
        let standing = match self
            .authorise_payer(
                &terminal,
                SaleIntent {
                    identification_request_id: order.identification_request_id,
                    request_id,
                    terms: Terms {
                        amount_minor: order.amount_minor,
                        currency: order.currency,
                        reference: &order.reference,
                    },
                    started,
                },
            )
            .await
            .map_err(|kind| ApiError::new(kind).for_request(&request_text))?
        {
            Ok(standing) => standing,
            Err(refusal) => {
                self.metrics.paid(refusal.status);

                return Ok(refusal);
            }
        };
        let service = Arc::clone(self);
        let settlement = Settlement {
            request_text: request_text.clone(),
            payer: standing.user_id(),
            resumed: matches!(standing, Standing::Resumed { .. }),
            started,
        };
        let task = tokio::spawn(
            async move { service.settle_sale(&terminal, order, settlement).await }
                .instrument(tracing::Span::current()),
        );

        let answer = task.await.unwrap_or_else(|error| {
            tracing::error!(%error, "sale task failed; the sale may have gone through");

            Ok(SaleReport::unknown(&request_text, None).body)
        });

        if let Ok(body) = &answer {
            self.metrics.paid(body.status);
        }

        answer
    }

    /// The part of a sale that follows the spending of the decision: the intent, the
    /// processor and the result.
    async fn settle_sale(
        &self,
        terminal: &TerminalRecord,
        order: Order,
        settlement: Settlement,
    ) -> Result<PaymentResponseJson, ApiError> {
        let Settlement {
            request_text,
            payer,
            resumed,
            started,
        } = settlement;
        let request_text = request_text.as_str();
        let fail = |kind: ApiErrorKind| ApiError::new(kind).for_request(request_text);
        let intent = self.payment_event(terminal, request_text, Some(payer), "SALE_REQUESTED");

        self.audit_required_stage(intent, started, Some("requested"))
            .await
            .map_err(fail)?;

        let answer: Result<SaleResponse, MessagingError> = self
            .payment_bus
            .call(
                &Subject::PAYMENT_SALE,
                &SaleRequest {
                    envelope: Some(Envelope::new(request_text, SERVICE)),
                    tenant_id: terminal.tenant_id.to_string(),
                    terminal_id: terminal.id.to_string(),
                    user_id: payer.to_string(),
                    idempotency_key: request_text.to_owned(),
                    amount_minor: order.amount_minor,
                    currency: order.currency.to_owned(),
                    merchant_reference: order.reference,
                },
            )
            .await;
        let report = Self::sale_report(request_text, answer, resumed).map_err(fail)?;

        tracing::info!(status = report.body.status, "payment answered");

        let result = self.payment_event(terminal, request_text, Some(payer), &report.audit_reason);

        self.audit_durable(result, started, Some(report.body.status))
            .await;

        Ok(report.body)
    }

    /// Decides whether the payment may go ahead and who pays. The payer is the user of the
    /// identification decision, spent here. `Ok(Err(..))` is the refusal to give the terminal;
    /// an `Err` is an outage, in which nothing was spent that a retry cannot recognise. The
    /// standing says whether this is the first attempt or a retry.
    async fn authorise_payer(
        &self,
        terminal: &TerminalRecord,
        intent: SaleIntent<'_>,
    ) -> Result<Result<Standing, PaymentResponseJson>, ApiErrorKind> {
        let SaleIntent {
            identification_request_id,
            request_id,
            terms,
            started,
        } = intent;
        let request_text = request_id.to_string();
        let attempt = Attempt {
            payment_request_id: request_id,
            terms,
            now_unix: (self.clock)(),
        };
        let standing = match self
            .decisions
            .inspect(terminal, identification_request_id, attempt)
            .await?
        {
            Ok(standing) => standing,
            Err(refusal) => {
                return Ok(Err(self
                    .known_sale_or_refuse(terminal, &request_text, refusal, started)
                    .await));
            }
        };
        let payer = standing.user_id();

        // A retry of a spent decision is not a new charge: the payer was checked when the
        // decision was spent, and the first attempt may already have been approved. A payer
        // blocked since then must not turn it into a `declined`, which the terminal takes as
        // "nothing was charged"; the adapter answers with what it stored.
        if matches!(standing, Standing::Resumed { .. }) {
            return Ok(Ok(standing));
        }

        if !self
            .directory
            .user_exists(terminal.tenant_id, payer)
            .await
            .map_err(|error| {
                tracing::error!(%error, "user lookup failed");

                ApiErrorKind::TemporarilyUnavailable
            })?
        {
            self.deny(terminal, &request_text, "PAYER_NOT_ACTIVE").await;

            return Ok(Err(Self::declined(&request_text, "not_permitted")));
        }

        if let Err(refusal) = self
            .decisions
            .spend(terminal, identification_request_id, payer, attempt)
            .await?
        {
            return Ok(Err(self
                .known_sale_or_refuse(terminal, &request_text, refusal, started)
                .await));
        }

        Ok(Ok(standing))
    }

    /// Reverses a payment of this terminal. It needs no identification: the processor is
    /// asked about a payment this terminal made, and the adapter refuses any other terminal's.
    ///
    /// Audit policy as for a sale: the intent first, and the void is refused when it cannot
    /// be stored. Like a sale, it runs in a task a client disconnect cannot cancel, and a
    /// failed task is answered as `unknown`.
    #[tracing::instrument(skip_all)]
    pub(crate) async fn void(
        self: &Arc<Self>,
        fingerprint: Option<&ClientCertFingerprint>,
        headers: &HeaderMap,
        payment_id: &str,
    ) -> Result<VoidResponseJson, ApiError> {
        let started = Instant::now();
        let (terminal, meta) = self.admit(fingerprint, headers, false).await?;
        let request_text = meta.request_id.to_string();
        let payment = Uuid::parse_str(payment_id)
            .map_err(|_| ApiError::new(ApiErrorKind::InvalidRequest).for_request(&request_text))?;
        let service = Arc::clone(self);
        let task_request = request_text.clone();
        let task = tokio::spawn(
            async move {
                service
                    .settle_void(&terminal, &task_request, payment, started)
                    .await
            }
            .instrument(tracing::Span::current()),
        );

        task.await.unwrap_or_else(|error| {
            tracing::error!(%error, "void task failed; the void may have gone through");

            Ok(VoidResponseJson {
                payment_id: payment.to_string(),
                status: "unknown",
            })
        })
    }

    async fn settle_void(
        &self,
        terminal: &TerminalRecord,
        request_text: &str,
        payment: Uuid,
        started: Instant,
    ) -> Result<VoidResponseJson, ApiError> {
        let intent = self.payment_event(terminal, request_text, None, "VOID_REQUESTED");

        self.audit_required_stage(intent, started, Some("void_requested"))
            .await
            .map_err(|kind| ApiError::new(kind).for_request(request_text))?;

        let answer: Result<VoidResponse, MessagingError> = self
            .payment_bus
            .call(
                &Subject::PAYMENT_VOID,
                &VoidRequest {
                    envelope: Some(Envelope::new(request_text, SERVICE)),
                    tenant_id: terminal.tenant_id.to_string(),
                    terminal_id: terminal.id.to_string(),
                    payment_id: payment.to_string(),
                },
            )
            .await;
        let status = Self::void_status(answer);

        tracing::info!(status, "void answered");

        let result = self.payment_event(
            terminal,
            request_text,
            None,
            &format!("VOID_{}", status.to_uppercase()),
        );

        self.audit_durable(result, started, Some(status)).await;

        Ok(VoidResponseJson {
            payment_id: payment.to_string(),
            status,
        })
    }

    /// An audit event of kind payment; it never carries the amount.
    fn payment_event(
        &self,
        terminal: &TerminalRecord,
        request_id: &str,
        payer: Option<Uuid>,
        reason: &str,
    ) -> AuditEvent {
        AuditEvent {
            user_id: payer.map(|id| id.to_string()).unwrap_or_default(),
            reason: reason.to_owned(),
            ..self.audit(terminal, request_id, EventKind::Payment)
        }
    }

    /// A decision that cannot pay a NEW sale may still belong to a sale the processor already
    /// knows (the terminal lost power and resumes after the resume window). Whatever the
    /// decision window says, the stored result of that request id is the answer: answering
    /// `declined` for a sale that was approved would make the terminal charge again. Only an
    /// explicit "never seen" from the adapter lets the refusal stand; any other failure to ask
    /// is `unknown`, never `declined`.
    async fn known_sale_or_refuse(
        &self,
        terminal: &TerminalRecord,
        request_text: &str,
        refusal: Refusal,
        started: Instant,
    ) -> PaymentResponseJson {
        let answer: Result<StatusResponse, MessagingError> = self
            .payment_bus
            .call(
                &Subject::PAYMENT_STATUS,
                &StatusRequest {
                    envelope: Some(Envelope::new(request_text, SERVICE)),
                    tenant_id: terminal.tenant_id.to_string(),
                    terminal_id: terminal.id.to_string(),
                    payment_id: String::new(),
                    idempotency_key: request_text.to_owned(),
                },
            )
            .await;
        let report = match answer {
            Ok(response) if Outcome::try_from(response.outcome) == Ok(Outcome::Rejected) => {
                return self.refuse(terminal, request_text, refusal).await;
            }
            Ok(response) if Outcome::try_from(response.outcome) == Ok(Outcome::Ok) => {
                Self::sale_report(
                    request_text,
                    Ok(SaleResponse {
                        outcome: response.outcome,
                        status: response.status,
                        payment_id: response.payment_id,
                        reason: response.reason,
                        processor_reference: response.processor_reference,
                        ..SaleResponse::default()
                    }),
                    true,
                )
                .unwrap_or_else(|_| SaleReport::unknown(request_text, None))
            }
            Ok(_) => SaleReport::unknown(request_text, None),
            Err(error) => {
                tracing::error!(%error, "payment status of a refused sale could not be read");

                SaleReport::unknown(request_text, None)
            }
        };

        tracing::info!(
            status = report.body.status,
            "stored payment found for a refused sale"
        );

        let event = self.payment_event(terminal, request_text, None, &report.audit_reason);

        self.audit_durable(event, started, Some(report.body.status))
            .await;

        report.body
    }

    /// The terminal is told the decision cannot pay, and the refusal is audited with the
    /// precise reason (`DECISION_EXPIRED`, `DECISION_USED`, `DECISION_MISMATCH`).
    async fn refuse(
        &self,
        terminal: &TerminalRecord,
        request_id: &str,
        refusal: Refusal,
    ) -> PaymentResponseJson {
        self.metrics.decision_refused(refusal.audit_reason());
        self.deny(terminal, request_id, refusal.audit_reason())
            .await;

        Self::declined(request_id, "decision_invalid")
    }

    fn declined(
        request_id: &str,
        reason: &'static str,
    ) -> PaymentResponseJson {
        PaymentResponseJson {
            request_id: request_id.to_owned(),
            status: "declined",
            payment_id: None,
            reason: Some(reason),
        }
    }

    /// Maps what came back from the adapter to the terminal's answer, per the table in
    /// `docs/architecture/payments.md`. An `Err` is a request problem, which no money
    /// followed.
    ///
    /// "The adapter never got it" (nobody listening, or an adapter that could not store the
    /// request) proves nothing for a `resumed` sale: the first attempt may have been approved
    /// and only its answer lost, so the answer is `unknown`, never `declined`.
    fn sale_report(
        request_id: &str,
        answer: Result<SaleResponse, MessagingError>,
        resumed: bool,
    ) -> Result<SaleReport, ApiErrorKind> {
        let unavailable = |request_id: &str| {
            if resumed {
                SaleReport::unknown(request_id, None)
            } else {
                SaleReport::unavailable(request_id)
            }
        };
        let response = match answer {
            Ok(response) => response,
            Err(MessagingError::NoResponders { .. }) => {
                return Ok(unavailable(request_id));
            }
            Err(error) => {
                tracing::error!(%error, "payment-adapter did not answer; the sale may have gone through");

                return Ok(SaleReport::unknown(request_id, None));
            }
        };
        let payment_id = payment_id_of(&response.payment_id);

        match Outcome::try_from(response.outcome) {
            Ok(Outcome::Ok) => Ok(match PaymentStatus::try_from(response.status) {
                Ok(PaymentStatus::Approved) if payment_id.is_some() => {
                    SaleReport::new(request_id, "approved", payment_id, None)
                }
                Ok(PaymentStatus::Declined) => SaleReport::new(
                    request_id,
                    "declined",
                    payment_id,
                    Some(decline_name(response.reason)),
                ),
                _ => SaleReport::unknown(request_id, payment_id),
            }),
            Ok(Outcome::Unavailable) => Ok(unavailable(request_id)),
            Ok(Outcome::Rejected) => Err(
                if DeclineReason::try_from(response.reason)
                    == Ok(DeclineReason::IdempotencyConflict)
                {
                    ApiErrorKind::IdempotencyKeyReused
                } else {
                    ApiErrorKind::InvalidRequest
                },
            ),
            _ => Ok(SaleReport::unknown(request_id, payment_id)),
        }
    }

    fn void_status(answer: Result<VoidResponse, MessagingError>) -> &'static str {
        let Ok(response) = answer else {
            return "unknown";
        };

        if Outcome::try_from(response.outcome) != Ok(Outcome::Ok) {
            return "unknown";
        }

        match VoidResult::try_from(response.result) {
            Ok(VoidResult::Voided) => "voided",
            Ok(VoidResult::VoidFailed) => "void_failed",
            _ => "unknown",
        }
    }
}

#[cfg(test)]
#[path = "payments_tests.rs"]
mod tests;
