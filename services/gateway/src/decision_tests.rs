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

#[path = "decision_tests_extra.rs"]
mod extra;
