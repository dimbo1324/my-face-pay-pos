//! The table of `docs/architecture/payments.md`: what the adapter said, and what the terminal
//! is told. Every row that is not an explicit approval must never read as one.

use super::*;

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
    for currency in facepay_store::Currency::ALL {
        let order = request(currency.code()).validate();

        assert_eq!(order.map(|order| order.currency), Some(currency.code()));
    }

    for refused in ["EUR", "rub", "", "RUBX"] {
        assert!(
            request(refused).validate().is_none(),
            "`{refused}` must be refused"
        );
    }
}
