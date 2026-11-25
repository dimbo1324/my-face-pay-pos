//! How the placeholder bank interface is read. The rule is one-sided: only a reply that parses,
//! carries the expected version and payment id, and says exactly `approved` with a usable
//! reference is an approval; anything else is `unknown`, except a request nobody received.

#[path = "bank_edge_tests.rs"]
mod edge;

use super::*;
use facepay_messaging::InMemoryTransport;
use facepay_platform::testing::TestLogging;
use facepay_store::Currency;
use serde_json::json;

const SALE: &str = "bank.sale";
const VOID: &str = "bank.void";
const STATUS: &str = "bank.status";

/// What the stand answers: a function from the request to the reply bytes.
type Reply = Arc<dyn Fn(&serde_json::Value) -> Vec<u8> + Send + Sync>;

fn config() -> BankConfig {
    BankConfig {
        sale_subject: SALE.to_owned(),
        void_subject: VOID.to_owned(),
        status_subject: STATUS.to_owned(),
        sale_timeout_ms: 1_000,
        void_timeout_ms: 1_000,
        status_timeout_ms: 1_000,
    }
}

/// A processor whose stand serves `subject` with `reply`; no other subject has a listener.
fn processor(
    subject: &str,
    reply: Reply,
) -> NatsBankProcessor {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let transport = Arc::new(InMemoryTransport::new());

    transport.serve(
        subject,
        Arc::new(move |request: Bytes| {
            let reply = Arc::clone(&reply);

            Box::pin(async move {
                let request = serde_json::from_slice(&request).unwrap_or_default();

                Bytes::from(reply(&request))
            })
        }),
    );

    NatsBankProcessor::new(transport, config())
}

fn nobody_listening() -> NatsBankProcessor {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    NatsBankProcessor::new(Arc::new(InMemoryTransport::new()), config())
}

/// A well-formed reply about the very payment asked about, with `fields` merged over it.
fn says(fields: serde_json::Value) -> Reply {
    Arc::new(move |request| {
        let mut reply = json!({
            "version": 1,
            "paymentId": request["paymentId"],
        });

        for (key, value) in fields.as_object().unwrap() {
            reply[key] = value.clone();
        }

        serde_json::to_vec(&reply).unwrap()
    })
}

fn order() -> SaleOrder {
    SaleOrder {
        payment_id: Uuid::from_u128(10),
        tenant_id: Uuid::from_u128(1),
        terminal_id: Uuid::from_u128(2),
        user_id: Uuid::from_u128(3),
        amount_minor: 1_500,
        currency: Currency::Uyu,
        merchant_reference: None,
        trace: None,
    }
}

fn void_order() -> VoidOrder {
    VoidOrder {
        payment_id: Uuid::from_u128(10),
        processor_reference: Some("REF-1".to_owned()),
    }
}

fn query() -> StatusQuery {
    StatusQuery {
        payment_id: Uuid::from_u128(10),
        processor_reference: None,
    }
}

async fn sale_with(reply: Reply) -> SaleVerdict {
    processor(SALE, reply).sale(&order()).await
}

#[tokio::test]
async fn an_approved_reply_with_a_usable_reference_is_an_approval() {
    let verdict = sale_with(says(
        json!({"result": "approved", "processorReference": "AUTH-123.a_b:c"}),
    ))
    .await;

    assert_eq!(
        verdict,
        SaleVerdict::Approved {
            processor_reference: "AUTH-123.a_b:c".to_owned()
        }
    );
}

#[tokio::test]
async fn an_approval_without_a_reference_the_adapter_can_keep_is_unknown() {
    let long = "A".repeat(129);

    for reference in [
        json!(null),
        json!(""),
        json!("has space"),
        json!("a/b"),
        json!(long),
    ] {
        let verdict = sale_with(says(
            json!({"result": "approved", "processorReference": reference}),
        ))
        .await;

        assert_eq!(verdict, SaleVerdict::Unknown, "{reference}");
    }
}

#[tokio::test]
async fn a_reply_about_another_payment_or_another_version_is_not_understood() {
    let other_payment: Reply = Arc::new(|_| {
        serde_json::to_vec(&json!({
            "version": 1,
            "paymentId": Uuid::from_u128(99).to_string(),
            "result": "approved",
            "processorReference": "REF",
        }))
        .unwrap()
    });
    let other_version =
        says(json!({"version": 2, "result": "approved", "processorReference": "REF"}));

    assert_eq!(sale_with(other_payment).await, SaleVerdict::Unknown);
    assert_eq!(sale_with(other_version).await, SaleVerdict::Unknown);
}

#[tokio::test]
async fn garbage_and_oversized_replies_are_unknown() {
    let garbage: Reply = Arc::new(|_| b"<html>502</html>".to_vec());
    let oversized: Reply = Arc::new(|request| {
        serde_json::to_vec(&json!({
            "version": 1,
            "paymentId": request["paymentId"],
            "result": "approved",
            "processorReference": "REF",
            "padding": "x".repeat(20_000),
        }))
        .unwrap()
    });

    assert_eq!(sale_with(garbage).await, SaleVerdict::Unknown);
    assert_eq!(sale_with(oversized).await, SaleVerdict::Unknown);
}

#[tokio::test]
async fn a_result_nobody_defined_is_unknown() {
    for result in ["maybe", "APPROVED", "", "approved "] {
        let verdict = sale_with(says(json!({"result": result, "processorReference": "REF"}))).await;

        assert_eq!(verdict, SaleVerdict::Unknown, "{result:?}");
    }
}

#[tokio::test]
async fn a_decline_keeps_a_known_reason_and_folds_an_unknown_one_into_not_permitted() {
    let known = sale_with(says(
        json!({"result": "declined", "reason": "insufficient_funds"}),
    ))
    .await;
    let unknown = sale_with(says(
        json!({"result": "declined", "reason": "card_on_fire"}),
    ))
    .await;
    let absent = sale_with(says(json!({"result": "declined"}))).await;

    assert_eq!(
        known,
        SaleVerdict::Declined {
            reason: PaymentReason::InsufficientFunds,
            processor_reference: None
        }
    );

    for verdict in [unknown, absent] {
        assert_eq!(
            verdict,
            SaleVerdict::Declined {
                reason: PaymentReason::NotPermitted,
                processor_reference: None
            }
        );
    }
}

#[tokio::test]
async fn nobody_listening_is_unavailable_for_a_sale_and_unknown_for_everything_else() {
    let bank = nobody_listening();

    assert_eq!(bank.sale(&order()).await, SaleVerdict::Unavailable);
    assert_eq!(bank.void(&void_order()).await, VoidVerdict::Unknown);
    assert_eq!(bank.status(&query()).await, StatusVerdict::Unknown);
}

#[tokio::test(start_paused = true)]
async fn a_stand_that_never_answers_is_unknown_after_the_timeout() {
    let transport = Arc::new(InMemoryTransport::new());

    transport.serve(
        SALE,
        Arc::new(|_| {
            Box::pin(async {
                std::future::pending::<()>().await;

                Bytes::new()
            })
        }),
    );

    let verdict = NatsBankProcessor::new(transport, config())
        .sale(&order())
        .await;

    assert_eq!(verdict, SaleVerdict::Unknown);
}

#[tokio::test]
async fn a_void_is_voided_refused_or_unknown_and_nothing_else() {
    for (result, expected) in [
        ("voided", VoidVerdict::Voided),
        ("void_refused", VoidVerdict::Refused),
        ("approved", VoidVerdict::Unknown),
        ("declined", VoidVerdict::Unknown),
        ("whatever", VoidVerdict::Unknown),
    ] {
        let verdict = processor(VOID, says(json!({"result": result})))
            .void(&void_order())
            .await;

        assert_eq!(verdict, expected, "{result}");
    }
}

#[tokio::test]
async fn a_status_reading_covers_every_answer_the_stand_can_give() {
    let approved = processor(
        STATUS,
        says(json!({"result": "approved", "processorReference": "REF-7"})),
    )
    .status(&query())
    .await;
    let unreferenced = processor(STATUS, says(json!({"result": "approved"})))
        .status(&query())
        .await;
    let declined = processor(
        STATUS,
        says(json!({"result": "declined", "reason": "limit_exceeded"})),
    )
    .status(&query())
    .await;
    let voided = processor(STATUS, says(json!({"result": "voided"})))
        .status(&query())
        .await;
    let not_found = processor(STATUS, says(json!({"result": "not_found"})))
        .status(&query())
        .await;
    let surprise = processor(STATUS, says(json!({"result": "pending"})))
        .status(&query())
        .await;

    assert_eq!(
        approved,
        StatusVerdict::Approved {
            processor_reference: "REF-7".to_owned()
        }
    );
    assert_eq!(unreferenced, StatusVerdict::Unknown);
    assert_eq!(
        declined,
        StatusVerdict::Declined {
            reason: PaymentReason::LimitExceeded
        }
    );
    assert_eq!(voided, StatusVerdict::Voided);
    assert_eq!(not_found, StatusVerdict::NotFound);
    assert_eq!(surprise, StatusVerdict::Unknown);
}

/// A stand that remembers the last request it was sent and answers `reply`.
fn recording(reply: serde_json::Value) -> (Reply, Arc<std::sync::Mutex<serde_json::Value>>) {
    let seen = Arc::new(std::sync::Mutex::new(serde_json::Value::Null));
    let answer = says(reply);
    let kept = Arc::clone(&seen);

    (
        Arc::new(move |request| {
            *kept.lock().unwrap() = request.clone();

            answer(request)
        }),
        seen,
    )
}

#[tokio::test]
async fn the_void_and_status_requests_name_the_payment_and_nothing_else() {
    let (reply, seen) = recording(json!({"result": "voided"}));

    processor(VOID, reply).void(&void_order()).await;

    assert_eq!(
        *seen.lock().unwrap(),
        json!({
            "version": 1,
            "operation": "void",
            "paymentId": Uuid::from_u128(10).to_string(),
            "processorReference": "REF-1",
        })
    );

    let (reply, seen) = recording(json!({"result": "voided"}));

    processor(STATUS, reply).status(&query()).await;

    assert_eq!(
        *seen.lock().unwrap(),
        json!({
            "version": 1,
            "operation": "status",
            "paymentId": Uuid::from_u128(10).to_string(),
            "processorReference": null,
        })
    );
}
