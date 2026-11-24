//! The table of `docs/architecture/payments.md`: what the adapter said, and what the terminal
//! is told. Every row that is not an explicit approval must never read as one.

use super::*;
use crate::AuditOutbox;
use crate::AuditOutboxPolicy;
use crate::DigestKey;
use crate::GatewayBuses;
use crate::RateLimiter;
use crate::ReplayGuard;
use crate::service::GatewayStores;
use bytes::Bytes;
use facepay_messaging::AckFailure;
use facepay_messaging::Bus;
use facepay_messaging::InMemoryDecisionStore;
use facepay_messaging::InMemoryIdempotencyStore;
use facepay_messaging::InMemoryNonceStore;
use facepay_messaging::InMemoryOutboxStore;
use facepay_messaging::InMemoryTransport;
use facepay_platform::testing::TestLogging;
use facepay_store::Directory;
use facepay_store::InMemoryDirectory;
use prost::Message as _;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;
use std::time::Duration;

const NOW: i64 = 1_800_000_000;
const TIMESTAMP: &str = "2027-01-15T08:00:00Z";
const FINGERPRINT: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const REQUEST: &str = "req-1";
const PAYMENT: &str = "7a4f5c1e-2d3b-4c5d-8e6f-0a1b2c3d4e5f";

#[allow(
    clippy::unnecessary_wraps,
    reason = "it reads as the bus answer at every call site"
)]
fn answer(
    outcome: Outcome,
    status: PaymentStatus,
    payment_id: &str,
    reason: DeclineReason,
) -> Result<SaleResponse, MessagingError> {
    Ok(SaleResponse {
        outcome: outcome as i32,
        status: status as i32,
        payment_id: payment_id.to_owned(),
        reason: reason as i32,
        ..SaleResponse::default()
    })
}

fn report(
    answer: Result<SaleResponse, MessagingError>,
    resumed: bool,
) -> PaymentResponseJson {
    GatewayService::sale_report(REQUEST, answer, resumed)
        .expect("a payment answer, not a request problem")
        .body
}

fn silent() -> MessagingError {
    MessagingError::Request {
        subject: "facepay.payments.v1.sale".to_owned(),
        reason: "timed out".to_owned(),
    }
}

fn nobody() -> MessagingError {
    MessagingError::NoResponders {
        subject: "facepay.payments.v1.sale".to_owned(),
    }
}

#[test]
fn only_an_ok_approved_answer_with_a_payment_id_is_an_approval() {
    let body = report(
        answer(
            Outcome::Ok,
            PaymentStatus::Approved,
            PAYMENT,
            DeclineReason::Unspecified,
        ),
        false,
    );

    assert_eq!(body.status, "approved");
    assert_eq!(body.payment_id.as_deref(), Some(PAYMENT));
    assert_eq!(body.reason, None);
}

#[test]
fn an_approval_without_a_usable_payment_id_is_unknown() {
    for id in ["", "not-a-uuid"] {
        let body = report(
            answer(
                Outcome::Ok,
                PaymentStatus::Approved,
                id,
                DeclineReason::Unspecified,
            ),
            false,
        );

        assert_eq!(body.status, "unknown", "{id:?}");
        assert_eq!(body.payment_id, None);
    }
}

#[test]
fn a_decline_keeps_the_reason_the_contract_names_and_folds_the_rest_into_not_permitted() {
    for (reason, name) in [
        (DeclineReason::InsufficientFunds, "insufficient_funds"),
        (DeclineReason::LimitExceeded, "limit_exceeded"),
        (DeclineReason::ProcessorUnavailable, "processor_unavailable"),
        (DeclineReason::NotPermitted, "not_permitted"),
        (DeclineReason::InvalidRequest, "not_permitted"),
        (DeclineReason::Unspecified, "not_permitted"),
    ] {
        let body = report(
            answer(Outcome::Ok, PaymentStatus::Declined, PAYMENT, reason),
            false,
        );

        assert_eq!(body.status, "declined", "{reason:?}");
        assert_eq!(body.reason, Some(name), "{reason:?}");
    }
}

#[test]
fn every_other_status_is_unknown_and_keeps_the_payment_id() {
    for status in [
        PaymentStatus::Unknown,
        PaymentStatus::Unspecified,
        PaymentStatus::Voided,
        PaymentStatus::VoidUnknown,
    ] {
        let body = report(
            answer(Outcome::Ok, status, PAYMENT, DeclineReason::Unspecified),
            false,
        );

        assert_eq!(body.status, "unknown", "{status:?}");
        assert_eq!(body.payment_id.as_deref(), Some(PAYMENT));
    }
}

#[test]
fn a_status_number_nobody_defined_is_unknown() {
    let body = report(
        Ok(SaleResponse {
            outcome: Outcome::Ok as i32,
            status: 99,
            payment_id: PAYMENT.to_owned(),
            ..SaleResponse::default()
        }),
        false,
    );

    assert_eq!(body.status, "unknown");
}

#[test]
fn an_outcome_that_is_not_ok_is_never_an_approval() {
    for outcome in [Outcome::InternalError, Outcome::Unspecified] {
        let body = report(
            answer(
                outcome,
                PaymentStatus::Approved,
                PAYMENT,
                DeclineReason::Unspecified,
            ),
            false,
        );

        assert_eq!(body.status, "unknown", "{outcome:?}");
    }
}

#[test]
fn nobody_serving_or_a_refusal_to_store_declines_a_first_attempt_but_not_a_retry() {
    let first_silent = report(Err(nobody()), false);
    let first_refused = report(
        answer(
            Outcome::Unavailable,
            PaymentStatus::Unspecified,
            "",
            DeclineReason::Unspecified,
        ),
        false,
    );

    for body in [first_silent, first_refused] {
        assert_eq!(body.status, "declined");
        assert_eq!(body.reason, Some("processor_unavailable"));
    }

    let retry_silent = report(Err(nobody()), true);
    let retry_refused = report(
        answer(
            Outcome::Unavailable,
            PaymentStatus::Unspecified,
            "",
            DeclineReason::Unspecified,
        ),
        true,
    );

    for body in [retry_silent, retry_refused] {
        assert_eq!(
            body.status, "unknown",
            "the first attempt may have been approved"
        );
        assert_eq!(body.reason, None);
    }
}

#[test]
fn a_timeout_or_any_other_bus_failure_is_unknown_for_a_first_attempt_and_a_retry() {
    for resumed in [false, true] {
        assert_eq!(report(Err(silent()), resumed).status, "unknown");
        assert_eq!(
            report(
                Err(MessagingError::Decode {
                    subject: "facepay.payments.v1.sale".to_owned(),
                    reason: "garbage".to_owned(),
                }),
                resumed
            )
            .status,
            "unknown"
        );
    }
}

#[test]
fn a_refused_request_is_a_request_problem_not_a_payment_answer() {
    let invalid = GatewayService::sale_report(
        REQUEST,
        answer(
            Outcome::Rejected,
            PaymentStatus::Unspecified,
            "",
            DeclineReason::InvalidRequest,
        ),
        false,
    );
    let conflict = GatewayService::sale_report(
        REQUEST,
        answer(
            Outcome::Rejected,
            PaymentStatus::Unspecified,
            "",
            DeclineReason::IdempotencyConflict,
        ),
        false,
    );

    assert!(matches!(invalid, Err(ApiErrorKind::InvalidRequest)));
    assert!(matches!(conflict, Err(ApiErrorKind::IdempotencyKeyReused)));
}

#[test]
fn a_decline_reason_name_never_leaks_an_internal_variant() {
    assert_eq!(
        decline_name(DeclineReason::IdempotencyConflict as i32),
        "not_permitted"
    );
    assert_eq!(decline_name(12_345), "not_permitted");
}

fn request(currency: &str) -> PaymentRequestJson {
    serde_json::from_value(serde_json::json!({
        "identificationRequestId": PAYMENT,
        "amount": { "minor": 1_000, "currency": currency },
    }))
    .unwrap_or_else(|error| panic!("the request parses: {error}"))
}

#[test]
fn every_registered_currency_is_accepted_and_nothing_else() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    for currency in facepay_store::Currency::ALL {
        let order = request(currency.code()).validate();

        assert_eq!(order.map(|order| order.currency), Some(currency.code()));
    }

    for refused in ["EUR", "uyu", "usd", "rub", "", "RUBX", "UYU "] {
        assert!(
            request(refused).validate().is_none(),
            "`{refused}` must be refused"
        );
    }
}

#[test]
fn amount_minor_boundaries_reject_non_positive_and_accept_positive_up_to_max() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let with_minor = |minor: i64| -> PaymentRequestJson {
        serde_json::from_value(serde_json::json!({
            "identificationRequestId": PAYMENT,
            "amount": { "minor": minor, "currency": "UYU" },
        }))
        .unwrap()
    };

    for bad in [0, -1, i64::MIN] {
        assert!(with_minor(bad).validate().is_none(), "{bad}");
    }

    for good in [1, 1_500, i64::MAX] {
        let order = with_minor(good)
            .validate()
            .expect("positive amount accepted");

        assert_eq!(order.amount_minor, good);
    }
}

#[test]
fn reference_enforces_character_limit_and_forbids_control_characters() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let with_ref = |reference: &str| -> PaymentRequestJson {
        serde_json::from_value(serde_json::json!({
            "identificationRequestId": PAYMENT,
            "amount": { "minor": 1_000, "currency": "UYU" },
            "reference": reference,
        }))
        .unwrap()
    };
    let ascii_64 = "a".repeat(MAX_REFERENCE_CHARS);
    let unicode_64 = "é".repeat(MAX_REFERENCE_CHARS);
    let too_long = "a".repeat(MAX_REFERENCE_CHARS + 1);

    for good in ["", ascii_64.as_str(), unicode_64.as_str()] {
        let order = with_ref(good).validate().expect("valid reference");

        assert_eq!(order.reference, good);
    }

    for bad in [
        too_long.as_str(),
        "line\nbreak",
        "carriage\rreturn",
        "tab\there",
        "nul\0byte",
        "bell\x07char",
        "del\x7fchar",
        "nel\u{0085}char",
    ] {
        assert!(with_ref(bad).validate().is_none(), "{bad:?}");
    }
}

#[test]
fn unknown_fields_and_malformed_identification_id_are_rejected() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let top_extra = serde_json::json!({
        "identificationRequestId": PAYMENT,
        "amount": { "minor": 1_000, "currency": "UYU" },
        "extra": 1,
    });
    let nested_extra = serde_json::json!({
        "identificationRequestId": PAYMENT,
        "amount": { "minor": 1_000, "currency": "UYU", "extra": 1 },
    });

    assert!(serde_json::from_value::<PaymentRequestJson>(top_extra).is_err());
    assert!(serde_json::from_value::<PaymentRequestJson>(nested_extra).is_err());

    for bad_id in ["", "not-a-uuid", "12345"] {
        let parsed: PaymentRequestJson = serde_json::from_value(serde_json::json!({
            "identificationRequestId": bad_id,
            "amount": { "minor": 1_000, "currency": "UYU" },
        }))
        .unwrap();

        assert!(parsed.validate().is_none(), "{bad_id:?}");
    }
}

#[test]
fn void_status_maps_only_ok_voided_and_void_failed_and_folds_the_rest_to_unknown() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let void_answer = |outcome: Outcome, result: i32| {
        Ok(VoidResponse {
            outcome: outcome as i32,
            result,
            ..VoidResponse::default()
        })
    };

    assert_eq!(
        GatewayService::void_status(void_answer(Outcome::Ok, VoidResult::Voided as i32)),
        "voided"
    );
    assert_eq!(
        GatewayService::void_status(void_answer(Outcome::Ok, VoidResult::VoidFailed as i32)),
        "void_failed"
    );

    for result in [
        VoidResult::Unknown as i32,
        VoidResult::Unspecified as i32,
        99,
    ] {
        assert_eq!(
            GatewayService::void_status(void_answer(Outcome::Ok, result)),
            "unknown"
        );
    }

    for outcome in [
        Outcome::Unavailable,
        Outcome::Rejected,
        Outcome::InternalError,
        Outcome::Unspecified,
    ] {
        assert_eq!(
            GatewayService::void_status(void_answer(outcome, VoidResult::Voided as i32)),
            "unknown",
            "non-OK outcome must never report voided"
        );
    }

    assert_eq!(GatewayService::void_status(Err(nobody())), "unknown");
    assert_eq!(GatewayService::void_status(Err(silent())), "unknown");
}

struct PaymentRig {
    service: Arc<GatewayService>,
    transport: Arc<InMemoryTransport>,
    terminal: TerminalRecord,
    user_id: Uuid,
}

impl PaymentRig {
    async fn new() -> Self {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let directory = Arc::new(InMemoryDirectory::new());
        let tenant_id = directory.add_tenant(false);
        let terminal_id = directory.add_terminal(tenant_id, FINGERPRINT, false);
        let user_id = directory.create_user(tenant_id, None).await.unwrap();
        let transport = Arc::new(InMemoryTransport::new());
        let service = Arc::new(GatewayService::new(
            GatewayStores {
                directory,
                idempotency: Arc::new(InMemoryIdempotencyStore::new()),
                enrollment_digest_key: DigestKey::from_bytes((0_u8..32).collect()).unwrap(),
                decisions: Arc::new(InMemoryDecisionStore::new()),
                audit_outbox: Arc::new(AuditOutbox::new(
                    Arc::new(InMemoryOutboxStore::new()),
                    Bus::new(transport.clone()),
                    Arc::new(|| NOW),
                    AuditOutboxPolicy::default(),
                )),
            },
            GatewayBuses {
                general: Bus::new(transport.clone()),
                payments: Bus::new(transport.clone()),
                payment_timeout: Duration::from_secs(30),
            },
            ReplayGuard::new(Arc::new(InMemoryNonceStore::new()), 60),
            RateLimiter::new(100, Duration::from_secs(60)),
            Arc::new(|| NOW),
        ));

        Self {
            service,
            transport,
            terminal: TerminalRecord {
                id: terminal_id,
                tenant_id,
                can_enroll: false,
            },
            user_id,
        }
    }

    async fn issue_decision(
        &self,
        issued_at: i64,
    ) -> Uuid {
        let id = Uuid::new_v4();

        assert!(
            self.service
                .decisions
                .issue(&self.terminal, id, self.user_id, issued_at)
                .await
                .unwrap()
        );

        id
    }

    fn audited(&self) -> Vec<AuditEvent> {
        self.transport
            .published()
            .iter()
            .map(|(_, payload)| AuditEvent::decode(payload.clone()).unwrap())
            .collect()
    }
}

fn terminal_headers() -> HeaderMap {
    let mut headers = HeaderMap::new();

    headers.insert("x-request-id", Uuid::new_v4().to_string().parse().unwrap());
    headers.insert(
        "x-nonce",
        Uuid::new_v4().simple().to_string().parse().unwrap(),
    );
    headers.insert("x-timestamp", TIMESTAMP.parse().unwrap());

    headers
}

fn fingerprint() -> ClientCertFingerprint {
    ClientCertFingerprint(FINGERPRINT.to_owned())
}

fn sale_body(identification_id: Uuid) -> Vec<u8> {
    serde_json::json!({
        "identificationRequestId": identification_id,
        "amount": { "minor": 2_500, "currency": "UYU" },
        "reference": "receipt-1",
    })
    .to_string()
    .into_bytes()
}

#[tokio::test]
async fn pay_maps_adapter_approval_with_empty_or_non_uuid_payment_id_to_unknown() {
    for bad_payment_id in ["", "not-a-uuid"] {
        let rig = PaymentRig::new().await;
        let identification = rig.issue_decision(NOW).await;
        let id_copy = bad_payment_id.to_owned();

        rig.transport.serve(
            Subject::PAYMENT_SALE.name(),
            Arc::new(move |_| {
                let payment_id = id_copy.clone();

                Box::pin(async move {
                    Bytes::from(
                        SaleResponse {
                            outcome: Outcome::Ok as i32,
                            status: PaymentStatus::Approved as i32,
                            payment_id,
                            ..SaleResponse::default()
                        }
                        .encode_to_vec(),
                    )
                })
            }),
        );

        let response = rig
            .service
            .pay(
                Some(&fingerprint()),
                &terminal_headers(),
                &sale_body(identification),
            )
            .await
            .unwrap();

        assert_eq!(response.status, "unknown", "{bad_payment_id:?}");
        assert_eq!(response.payment_id, None);
        assert_eq!(response.reason, None);

        let reasons: Vec<String> = rig
            .audited()
            .into_iter()
            .map(|event| event.reason)
            .collect();

        assert_eq!(reasons, ["SALE_REQUESTED", "SALE_UNKNOWN"]);
    }
}

#[tokio::test]
async fn void_refuses_malformed_payment_id_without_calling_adapter_or_auditing() {
    let rig = PaymentRig::new().await;
    let calls = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&calls);

    rig.transport.serve(
        Subject::PAYMENT_VOID.name(),
        Arc::new(move |_| {
            count.fetch_add(1, Ordering::SeqCst);

            Box::pin(async { Bytes::new() })
        }),
    );

    for bad_id in ["", "not-a-uuid", "123"] {
        let error = rig
            .service
            .void(Some(&fingerprint()), &terminal_headers(), bad_id)
            .await
            .unwrap_err();

        assert_eq!(error.kind(), ApiErrorKind::InvalidRequest, "{bad_id:?}");
    }

    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert_eq!(rig.audited().len(), 0);
}

#[tokio::test]
async fn pay_and_void_fail_closed_when_intent_audit_cannot_be_stored() {
    let rig = PaymentRig::new().await;
    let identification = rig.issue_decision(NOW).await;
    let calls = Arc::new(AtomicUsize::new(0));
    let sale_count = Arc::clone(&calls);
    let void_count = Arc::clone(&calls);

    rig.transport.serve(
        Subject::PAYMENT_SALE.name(),
        Arc::new(move |_| {
            sale_count.fetch_add(1, Ordering::SeqCst);

            Box::pin(async { Bytes::new() })
        }),
    );
    rig.transport.serve(
        Subject::PAYMENT_VOID.name(),
        Arc::new(move |_| {
            void_count.fetch_add(1, Ordering::SeqCst);

            Box::pin(async { Bytes::new() })
        }),
    );
    rig.transport.fail_next_acks(2, AckFailure::Refused);

    let sale_err = rig
        .service
        .pay(
            Some(&fingerprint()),
            &terminal_headers(),
            &sale_body(identification),
        )
        .await
        .unwrap_err();

    assert_eq!(sale_err.kind(), ApiErrorKind::TemporarilyUnavailable);

    rig.transport.fail_next_acks(2, AckFailure::Refused);

    let void_err = rig
        .service
        .void(Some(&fingerprint()), &terminal_headers(), PAYMENT)
        .await
        .unwrap_err();

    assert_eq!(void_err.kind(), ApiErrorKind::TemporarilyUnavailable);
    assert_eq!(calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn expired_decision_status_check_maps_bad_approval_and_outage_to_unknown() {
    let rig = PaymentRig::new().await;
    let expired = rig.issue_decision(NOW - 200).await;

    // Adapter returns Approved with empty payment_id on status check -> must be unknown.
    rig.transport.serve(
        Subject::PAYMENT_STATUS.name(),
        Arc::new(|_| {
            Box::pin(async {
                Bytes::from(
                    StatusResponse {
                        outcome: Outcome::Ok as i32,
                        status: PaymentStatus::Approved as i32,
                        payment_id: String::new(),
                        ..StatusResponse::default()
                    }
                    .encode_to_vec(),
                )
            })
        }),
    );

    let bad_approval = rig
        .service
        .pay(
            Some(&fingerprint()),
            &terminal_headers(),
            &sale_body(expired),
        )
        .await
        .unwrap();

    assert_eq!(bad_approval.status, "unknown");
    assert_eq!(bad_approval.payment_id, None);

    // No status handler at all -> outage must answer unknown, never declined.
    let offline = PaymentRig::new().await;
    let offline_expired = offline.issue_decision(NOW - 200).await;
    let outage = offline
        .service
        .pay(
            Some(&fingerprint()),
            &terminal_headers(),
            &sale_body(offline_expired),
        )
        .await
        .unwrap();

    assert_eq!(outage.status, "unknown");
    assert_eq!(outage.reason, None);
}
