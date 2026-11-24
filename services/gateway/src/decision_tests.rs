use super::*;
use facepay_messaging::InMemoryDecisionStore;
use facepay_messaging::MessagingError;
use facepay_platform::testing::TestLogging;
use std::pin::Pin;
use tokio::sync::Barrier;

const TENANT: Uuid = Uuid::from_u128(1);
const OTHER_TENANT: Uuid = Uuid::from_u128(100);
const TERMINAL: Uuid = Uuid::from_u128(2);
const OTHER_TERMINAL: Uuid = Uuid::from_u128(3);
const USER: Uuid = Uuid::from_u128(4);
const IDENTIFICATION: Uuid = Uuid::from_u128(5);
const PAYMENT: Uuid = Uuid::from_u128(6);
const OTHER_PAYMENT: Uuid = Uuid::from_u128(7);
const ISSUED_AT: i64 = 1_000;
const PAYMENT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

/// The resume window of a ledger built with `PAYMENT_TIMEOUT`: the decision window, the
/// payment timeout and the second it is rounded up by.
const RESUME_WINDOW: i64 = DECISION_VALIDITY_SECONDS + 30 + 1;

struct FailingDecisionStore;

impl DecisionStore for FailingDecisionStore {
    fn issue<'life0, 'life1, 'async_trait>(
        &'life0 self,
        _key: &'life1 str,
        _record: Vec<u8>,
    ) -> Pin<Box<dyn Future<Output = Result<bool, MessagingError>> + Send + 'async_trait>>
    where
        'life0: 'async_trait,
        'life1: 'async_trait,
        Self: 'async_trait,
    {
        Box::pin(async { Err(MessagingError::JetStream("decision store down".to_owned())) })
    }

    fn lookup<'life0, 'life1, 'async_trait>(
        &'life0 self,
        _key: &'life1 str,
    ) -> Pin<Box<dyn Future<Output = Result<Option<Vec<u8>>, MessagingError>> + Send + 'async_trait>>
    where
        'life0: 'async_trait,
        'life1: 'async_trait,
        Self: 'async_trait,
    {
        Box::pin(async { Err(MessagingError::JetStream("decision store down".to_owned())) })
    }

    fn consume<'life0, 'life1, 'async_trait>(
        &'life0 self,
        _key: &'life1 str,
        _receipt: Vec<u8>,
    ) -> Pin<Box<dyn Future<Output = Result<Consumption, MessagingError>> + Send + 'async_trait>>
    where
        'life0: 'async_trait,
        'life1: 'async_trait,
        Self: 'async_trait,
    {
        Box::pin(async { Err(MessagingError::JetStream("decision store down".to_owned())) })
    }

    fn receipt<'life0, 'life1, 'async_trait>(
        &'life0 self,
        _key: &'life1 str,
    ) -> Pin<Box<dyn Future<Output = Result<Option<Vec<u8>>, MessagingError>> + Send + 'async_trait>>
    where
        'life0: 'async_trait,
        'life1: 'async_trait,
        Self: 'async_trait,
    {
        Box::pin(async { Err(MessagingError::JetStream("decision store down".to_owned())) })
    }
}

fn terminal(id: Uuid) -> TerminalRecord {
    TerminalRecord {
        id,
        tenant_id: TENANT,
        can_enroll: false,
    }
}

fn terminal_in(
    tenant_id: Uuid,
    id: Uuid,
) -> TerminalRecord {
    TerminalRecord {
        id,
        tenant_id,
        can_enroll: false,
    }
}

fn terms(amount_minor: i64) -> Terms<'static> {
    Terms {
        amount_minor,
        currency: "UYU",
        reference: "",
    }
}

fn attempt(
    payment: Uuid,
    amount_minor: i64,
    now_unix: i64,
) -> Attempt<'static> {
    Attempt {
        payment_request_id: payment,
        terms: terms(amount_minor),
        now_unix,
    }
}

/// A ledger holding one decision issued to `TERMINAL` at `ISSUED_AT`.
async fn ledger() -> DecisionLedger {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let ledger = DecisionLedger::new(Arc::new(InMemoryDecisionStore::new()), PAYMENT_TIMEOUT);

    assert!(
        ledger
            .issue(&terminal(TERMINAL), IDENTIFICATION, USER, ISSUED_AT)
            .await
            .unwrap()
    );

    ledger
}

#[tokio::test]
async fn a_fresh_decision_names_its_user_and_is_not_spent_by_looking() {
    let ledger = ledger().await;
    let looked = ledger
        .inspect(
            &terminal(TERMINAL),
            IDENTIFICATION,
            attempt(PAYMENT, 1_500, ISSUED_AT + 5),
        )
        .await
        .unwrap();
    let again = ledger
        .inspect(
            &terminal(TERMINAL),
            IDENTIFICATION,
            attempt(PAYMENT, 1_500, ISSUED_AT + 6),
        )
        .await
        .unwrap();

    assert_eq!(looked, Ok(Standing::Fresh { user_id: USER }));
    assert_eq!(again, looked);
}

#[tokio::test]
async fn a_request_id_that_already_has_a_decision_cannot_be_issued_again() {
    let ledger = ledger().await;
    let second = ledger
        .issue(
            &terminal(TERMINAL),
            IDENTIFICATION,
            OTHER_PAYMENT,
            ISSUED_AT,
        )
        .await
        .unwrap();

    assert!(!second, "a terminal must not overwrite its own decision");
}

#[tokio::test]
async fn a_decision_nobody_issued_is_unknown() {
    let ledger = ledger().await;
    let answer = ledger
        .inspect(
            &terminal(TERMINAL),
            Uuid::from_u128(99),
            attempt(PAYMENT, 1_500, ISSUED_AT),
        )
        .await
        .unwrap();

    assert_eq!(answer, Err(Refusal::Unknown));
}

#[tokio::test]
async fn another_terminal_can_neither_see_nor_spend_the_decision() {
    let ledger = ledger().await;
    let other = terminal(OTHER_TERMINAL);
    let seen = ledger
        .inspect(
            &other,
            IDENTIFICATION,
            attempt(PAYMENT, 1_500, ISSUED_AT + 1),
        )
        .await
        .unwrap();

    assert_eq!(seen, Err(Refusal::Unknown));

    let spent = ledger
        .spend(
            &other,
            IDENTIFICATION,
            USER,
            attempt(PAYMENT, 1_500, ISSUED_AT + 1),
        )
        .await
        .unwrap();

    assert_eq!(
        spent,
        Ok(Standing::Fresh { user_id: USER }),
        "its own key is empty, so it spends nothing of the first terminal's"
    );
    assert_eq!(
        ledger
            .inspect(
                &terminal(TERMINAL),
                IDENTIFICATION,
                attempt(PAYMENT, 1_500, ISSUED_AT + 2),
            )
            .await
            .unwrap(),
        Ok(Standing::Fresh { user_id: USER }),
        "the first terminal's decision is untouched"
    );
}

#[tokio::test]
async fn a_decision_older_than_its_window_is_expired() {
    let ledger = ledger().await;
    let edge = ledger
        .inspect(
            &terminal(TERMINAL),
            IDENTIFICATION,
            attempt(PAYMENT, 1_500, ISSUED_AT + DECISION_VALIDITY_SECONDS),
        )
        .await
        .unwrap();
    let late = ledger
        .inspect(
            &terminal(TERMINAL),
            IDENTIFICATION,
            attempt(PAYMENT, 1_500, ISSUED_AT + DECISION_VALIDITY_SECONDS + 1),
        )
        .await
        .unwrap();

    assert_eq!(edge, Ok(Standing::Fresh { user_id: USER }));
    assert_eq!(late, Err(Refusal::Expired));
}

#[tokio::test]
async fn the_first_spend_wins_and_another_payment_is_refused_as_used() {
    let ledger = ledger().await;
    let first = ledger
        .spend(
            &terminal(TERMINAL),
            IDENTIFICATION,
            USER,
            attempt(PAYMENT, 1_500, ISSUED_AT + 1),
        )
        .await
        .unwrap();
    let second = ledger
        .spend(
            &terminal(TERMINAL),
            IDENTIFICATION,
            USER,
            attempt(OTHER_PAYMENT, 1_500, ISSUED_AT + 2),
        )
        .await
        .unwrap();

    assert_eq!(first, Ok(Standing::Fresh { user_id: USER }));
    assert_eq!(second, Err(Refusal::Used));
}

#[tokio::test]
async fn two_payments_racing_for_one_decision_get_exactly_one_charge() {
    let ledger = Arc::new(ledger().await);
    let spend = |payment: Uuid| {
        let ledger = Arc::clone(&ledger);

        tokio::spawn(async move {
            ledger
                .spend(
                    &terminal(TERMINAL),
                    IDENTIFICATION,
                    USER,
                    attempt(payment, 1_500, ISSUED_AT + 1),
                )
                .await
                .unwrap()
        })
    };
    let (one, two) = tokio::join!(spend(PAYMENT), spend(OTHER_PAYMENT));
    let answers = [one.unwrap(), two.unwrap()];
    let fresh = answers
        .iter()
        .filter(|answer| matches!(answer, Ok(Standing::Fresh { .. })))
        .count();

    assert_eq!(fresh, 1, "{answers:?}");
    assert!(answers.contains(&Err(Refusal::Used)), "{answers:?}");
}

#[tokio::test]
async fn the_same_payment_resumes_within_the_window_and_not_after() {
    let ledger = ledger().await;
    let spent_at = ISSUED_AT + 1;

    ledger
        .spend(
            &terminal(TERMINAL),
            IDENTIFICATION,
            USER,
            attempt(PAYMENT, 1_500, spent_at),
        )
        .await
        .unwrap()
        .unwrap();

    let window = RESUME_WINDOW;
    let inside = ledger
        .inspect(
            &terminal(TERMINAL),
            IDENTIFICATION,
            attempt(PAYMENT, 1_500, spent_at + window),
        )
        .await
        .unwrap();
    let after = ledger
        .inspect(
            &terminal(TERMINAL),
            IDENTIFICATION,
            attempt(PAYMENT, 1_500, spent_at + window + 1),
        )
        .await
        .unwrap();
    let respent = ledger
        .spend(
            &terminal(TERMINAL),
            IDENTIFICATION,
            USER,
            attempt(PAYMENT, 1_500, spent_at + 10),
        )
        .await
        .unwrap();

    assert_eq!(inside, Ok(Standing::Resumed { user_id: USER }));
    assert_eq!(after, Err(Refusal::Used));
    assert_eq!(respent, Ok(Standing::Resumed { user_id: USER }));
}

#[tokio::test]
async fn a_retry_with_other_terms_is_never_a_resume() {
    let ledger = ledger().await;

    ledger
        .spend(
            &terminal(TERMINAL),
            IDENTIFICATION,
            USER,
            attempt(PAYMENT, 1_500, ISSUED_AT + 1),
        )
        .await
        .unwrap()
        .unwrap();

    let dearer = ledger
        .inspect(
            &terminal(TERMINAL),
            IDENTIFICATION,
            attempt(PAYMENT, 9_999, ISSUED_AT + 2),
        )
        .await
        .unwrap();

    assert_eq!(dearer, Err(Refusal::Used));
}

#[tokio::test]
async fn a_receipt_that_cannot_be_read_is_somebody_elses() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let store = Arc::new(InMemoryDecisionStore::new());
    let ledger = DecisionLedger::new(store.clone(), PAYMENT_TIMEOUT);
    let key = format!("{TENANT}.{TERMINAL}.{IDENTIFICATION}");

    store.consume(&key, b"not json".to_vec()).await.unwrap();

    let answer = ledger
        .inspect(
            &terminal(TERMINAL),
            IDENTIFICATION,
            attempt(PAYMENT, 1_500, ISSUED_AT),
        )
        .await
        .unwrap();

    assert_eq!(answer, Err(Refusal::Used));
}

#[tokio::test]
async fn a_longer_payment_timeout_widens_the_resume_window() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let ledger = DecisionLedger::new(
        Arc::new(InMemoryDecisionStore::new()),
        std::time::Duration::from_secs(100),
    );

    ledger
        .issue(&terminal(TERMINAL), IDENTIFICATION, USER, ISSUED_AT)
        .await
        .unwrap();
    ledger
        .spend(
            &terminal(TERMINAL),
            IDENTIFICATION,
            USER,
            attempt(PAYMENT, 1_500, ISSUED_AT),
        )
        .await
        .unwrap()
        .unwrap();

    let at_the_old_limit = ledger
        .inspect(
            &terminal(TERMINAL),
            IDENTIFICATION,
            attempt(PAYMENT, 1_500, ISSUED_AT + RESUME_WINDOW + 1),
        )
        .await
        .unwrap();

    assert_eq!(at_the_old_limit, Ok(Standing::Resumed { user_id: USER }));
}

#[test]
fn every_refusal_is_audited_under_its_own_reason() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    assert_eq!(Refusal::Unknown.audit_reason(), "DECISION_MISMATCH");
    assert_eq!(Refusal::Expired.audit_reason(), "DECISION_EXPIRED");
    assert_eq!(Refusal::Used.audit_reason(), "DECISION_USED");
}

#[tokio::test]
async fn another_tenant_can_neither_see_nor_spend_the_decision() {
    let ledger = ledger().await;
    let foreign = terminal_in(OTHER_TENANT, TERMINAL);
    let seen = ledger
        .inspect(
            &foreign,
            IDENTIFICATION,
            attempt(PAYMENT, 1_500, ISSUED_AT + 1),
        )
        .await
        .unwrap();

    assert_eq!(seen, Err(Refusal::Unknown));

    let foreign_spend = ledger
        .spend(
            &foreign,
            IDENTIFICATION,
            USER,
            attempt(PAYMENT, 1_500, ISSUED_AT + 1),
        )
        .await
        .unwrap();

    assert_eq!(foreign_spend, Ok(Standing::Fresh { user_id: USER }));
    assert_eq!(
        ledger
            .inspect(
                &terminal(TERMINAL),
                IDENTIFICATION,
                attempt(PAYMENT, 1_500, ISSUED_AT + 2),
            )
            .await
            .unwrap(),
        Ok(Standing::Fresh { user_id: USER }),
        "the owning tenant's decision stays fresh"
    );
}

#[tokio::test]
async fn a_retry_with_altered_amount_currency_or_reference_is_refused_on_inspect_and_spend() {
    let ledger = ledger().await;
    let original = Attempt {
        payment_request_id: PAYMENT,
        terms: Terms {
            amount_minor: 1_500,
            currency: "UYU",
            reference: "order-1",
        },
        now_unix: ISSUED_AT + 1,
    };

    assert_eq!(
        ledger
            .spend(&terminal(TERMINAL), IDENTIFICATION, USER, original)
            .await
            .unwrap(),
        Ok(Standing::Fresh { user_id: USER })
    );

    let altered = [
        Terms {
            amount_minor: 1_501,
            currency: "UYU",
            reference: "order-1",
        },
        Terms {
            amount_minor: 1_500,
            currency: "USD",
            reference: "order-1",
        },
        Terms {
            amount_minor: 1_500,
            currency: "UYU",
            reference: "order-2",
        },
        Terms {
            amount_minor: 1_500,
            currency: "UYU",
            reference: "",
        },
    ];

    for bad_terms in altered {
        let retry = Attempt {
            payment_request_id: PAYMENT,
            terms: bad_terms,
            now_unix: ISSUED_AT + 2,
        };

        assert_eq!(
            ledger
                .inspect(&terminal(TERMINAL), IDENTIFICATION, retry)
                .await
                .unwrap(),
            Err(Refusal::Used),
            "inspect must refuse {bad_terms:?}"
        );
        assert_eq!(
            ledger
                .spend(&terminal(TERMINAL), IDENTIFICATION, USER, retry)
                .await
                .unwrap(),
            Err(Refusal::Used),
            "spend must refuse {bad_terms:?}"
        );
    }
}

#[test]
fn terms_digest_length_delimits_currency_and_reference() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let left = Terms {
        amount_minor: 500,
        currency: "AB",
        reference: "C",
    };
    let right = Terms {
        amount_minor: 500,
        currency: "A",
        reference: "BC",
    };

    assert_ne!(left.digest(USER), right.digest(USER));
}

#[tokio::test]
async fn a_legacy_receipt_without_timestamp_or_terms_never_resumes() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let store = Arc::new(InMemoryDecisionStore::new());
    let ledger = DecisionLedger::new(store.clone(), PAYMENT_TIMEOUT);
    let key = format!("{TENANT}.{TERMINAL}.{IDENTIFICATION}");
    let legacy = serde_json::json!({
        "paymentRequestId": PAYMENT,
        "userId": USER,
    });

    store
        .consume(&key, serde_json::to_vec(&legacy).unwrap())
        .await
        .unwrap();

    let answer = ledger
        .inspect(
            &terminal(TERMINAL),
            IDENTIFICATION,
            attempt(PAYMENT, 1_500, ISSUED_AT),
        )
        .await
        .unwrap();

    assert_eq!(answer, Err(Refusal::Used));
}

#[tokio::test]
async fn clock_rollback_before_spend_refuses_resumption() {
    let ledger = ledger().await;
    let spent_at = ISSUED_AT + 10;

    ledger
        .spend(
            &terminal(TERMINAL),
            IDENTIFICATION,
            USER,
            attempt(PAYMENT, 1_500, spent_at),
        )
        .await
        .unwrap()
        .unwrap();

    let rolled_back = attempt(PAYMENT, 1_500, spent_at - 1);

    assert_eq!(
        ledger
            .inspect(&terminal(TERMINAL), IDENTIFICATION, rolled_back)
            .await
            .unwrap(),
        Err(Refusal::Used)
    );
    assert_eq!(
        ledger
            .spend(&terminal(TERMINAL), IDENTIFICATION, USER, rolled_back)
            .await
            .unwrap(),
        Err(Refusal::Used)
    );
}

#[tokio::test]
async fn eight_concurrent_payments_racing_for_one_decision_get_exactly_one_fresh() {
    let ledger = Arc::new(ledger().await);
    let barrier = Arc::new(Barrier::new(8));
    let mut handles = Vec::with_capacity(8);

    for index in 0..8_u128 {
        let ledger = Arc::clone(&ledger);
        let barrier = Arc::clone(&barrier);

        handles.push(tokio::spawn(async move {
            barrier.wait().await;
            ledger
                .spend(
                    &terminal(TERMINAL),
                    IDENTIFICATION,
                    USER,
                    attempt(Uuid::from_u128(100 + index), 1_500, ISSUED_AT + 1),
                )
                .await
                .unwrap()
        }));
    }

    let mut fresh = 0;
    let mut used = 0;

    for handle in handles {
        match handle.await.unwrap() {
            Ok(Standing::Fresh { user_id }) if user_id == USER => fresh += 1,
            Err(Refusal::Used) => used += 1,
            other => panic!("unexpected race outcome: {other:?}"),
        }
    }

    assert_eq!((fresh, used), (1, 7));
}

#[tokio::test]
async fn a_corrupted_or_mismatched_decision_record_never_authorises_payment() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let store = Arc::new(InMemoryDecisionStore::new());
    let ledger = DecisionLedger::new(store.clone(), PAYMENT_TIMEOUT);
    let key = format!("{TENANT}.{TERMINAL}.{IDENTIFICATION}");

    store.issue(&key, b"not json".to_vec()).await.unwrap();

    assert_eq!(
        ledger
            .inspect(
                &terminal(TERMINAL),
                IDENTIFICATION,
                attempt(PAYMENT, 1_500, ISSUED_AT),
            )
            .await,
        Err(ApiErrorKind::TemporarilyUnavailable)
    );

    let wrong_owner_store = Arc::new(InMemoryDecisionStore::new());
    let wrong_owner_ledger = DecisionLedger::new(wrong_owner_store.clone(), PAYMENT_TIMEOUT);
    let foreign_record = serde_json::to_vec(&DecisionRecord {
        tenant_id: OTHER_TENANT,
        terminal_id: OTHER_TERMINAL,
        user_id: USER,
        issued_at_unix: ISSUED_AT,
    })
    .unwrap();

    wrong_owner_store.issue(&key, foreign_record).await.unwrap();

    assert_eq!(
        wrong_owner_ledger
            .inspect(
                &terminal(TERMINAL),
                IDENTIFICATION,
                attempt(PAYMENT, 1_500, ISSUED_AT),
            )
            .await,
        Ok(Err(Refusal::Unknown))
    );
}

#[tokio::test]
async fn a_decision_store_outage_fails_closed_on_every_operation() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let ledger = DecisionLedger::new(Arc::new(FailingDecisionStore), PAYMENT_TIMEOUT);

    assert_eq!(
        ledger
            .issue(&terminal(TERMINAL), IDENTIFICATION, USER, ISSUED_AT)
            .await,
        Err(ApiErrorKind::TemporarilyUnavailable)
    );
    assert_eq!(
        ledger
            .inspect(
                &terminal(TERMINAL),
                IDENTIFICATION,
                attempt(PAYMENT, 1_500, ISSUED_AT),
            )
            .await,
        Err(ApiErrorKind::TemporarilyUnavailable)
    );
    assert_eq!(
        ledger
            .spend(
                &terminal(TERMINAL),
                IDENTIFICATION,
                USER,
                attempt(PAYMENT, 1_500, ISSUED_AT),
            )
            .await,
        Err(ApiErrorKind::TemporarilyUnavailable)
    );
}
