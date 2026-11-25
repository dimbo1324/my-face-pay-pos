use super::*;
use facepay_messaging::InMemoryIdempotencyStore;
use facepay_messaging::MessagingError;
use facepay_platform::testing::TestLogging;
use std::pin::Pin;

const SCOPE: &str = "terminal-enrollment.tenant.terminal.key";

const NOW: i64 = 1_800_000_000;

struct FailingIdempotencyStore;

impl IdempotencyStore for FailingIdempotencyStore {
    fn recall<'life0, 'life1, 'async_trait>(
        &'life0 self,
        _key: &'life1 str,
    ) -> Pin<Box<dyn Future<Output = Result<Option<Vec<u8>>, MessagingError>> + Send + 'async_trait>>
    where
        'life0: 'async_trait,
        'life1: 'async_trait,
        Self: 'async_trait,
    {
        Box::pin(async { Err(MessagingError::JetStream("store down".to_owned())) })
    }

    fn remember<'life0, 'life1, 'async_trait>(
        &'life0 self,
        _key: &'life1 str,
        _value: Vec<u8>,
    ) -> Pin<Box<dyn Future<Output = Result<bool, MessagingError>> + Send + 'async_trait>>
    where
        'life0: 'async_trait,
        'life1: 'async_trait,
        Self: 'async_trait,
    {
        Box::pin(async { Err(MessagingError::JetStream("store down".to_owned())) })
    }

    fn replace<'life0, 'life1, 'async_trait>(
        &'life0 self,
        _key: &'life1 str,
        _value: Vec<u8>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MessagingError>> + Send + 'async_trait>>
    where
        'life0: 'async_trait,
        'life1: 'async_trait,
        Self: 'async_trait,
    {
        Box::pin(async { Err(MessagingError::JetStream("store down".to_owned())) })
    }

    fn forget<'life0, 'life1, 'async_trait>(
        &'life0 self,
        _key: &'life1 str,
    ) -> Pin<Box<dyn Future<Output = Result<(), MessagingError>> + Send + 'async_trait>>
    where
        'life0: 'async_trait,
        'life1: 'async_trait,
        Self: 'async_trait,
    {
        Box::pin(async { Err(MessagingError::JetStream("store down".to_owned())) })
    }
}

fn ledger(key_byte: u8) -> (EnrollmentLedger, Arc<InMemoryIdempotencyStore>) {
    let store = Arc::new(InMemoryIdempotencyStore::new());
    let ledger = EnrollmentLedger::new(
        store.clone(),
        DigestKey::from_bytes(
            (0_u8..32)
                .map(|index| index.wrapping_add(key_byte))
                .collect(),
        )
        .unwrap(),
    );

    (ledger, store)
}

fn response() -> EnrollmentResponseJson {
    EnrollmentResponseJson {
        request_id: "request".to_owned(),
        accepted: true,
        refusal: None,
        user_id: Some("user".to_owned()),
        template_id: Some("template".to_owned()),
        duplicate_of_user_id: None,
    }
}

async fn owned(
    ledger: &EnrollmentLedger,
    body: &[u8],
    now: i64,
) -> Reservation {
    match ledger.claim(SCOPE.to_owned(), body, now).await.unwrap() {
        Claim::Owned(reservation) => reservation,
        other => panic!("expected the key to be free, got {other:?}"),
    }
}

#[tokio::test]
async fn a_retry_while_the_first_request_works_does_not_get_the_key() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let (ledger, _) = ledger(1);
    let _first = owned(&ledger, b"enrollment body", NOW).await;

    let second = ledger
        .claim(SCOPE.to_owned(), b"enrollment body", NOW + 10)
        .await
        .unwrap();

    assert!(matches!(second, Claim::InProgress));
}

#[tokio::test]
async fn concurrent_claims_give_the_key_to_exactly_one() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let (ledger, _) = ledger(1);
    let ledger = Arc::new(ledger);
    let claims = (0..8).map(|_| {
        let ledger = ledger.clone();

        tokio::spawn(async move {
            ledger
                .claim(SCOPE.to_owned(), b"enrollment body", NOW)
                .await
                .unwrap()
        })
    });
    let mut owners = 0;

    for claim in claims {
        if matches!(claim.await.unwrap(), Claim::Owned(_)) {
            owners += 1;
        }
    }

    assert_eq!(owners, 1);
}

#[tokio::test]
async fn concurrent_stale_take_overs_give_the_key_to_exactly_one() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let (ledger, _) = ledger(1);
    let ledger = Arc::new(ledger);
    let _abandoned = owned(&ledger, b"enrollment body", NOW).await;
    let stale_now = NOW + RESERVATION_STALE_SECONDS;
    let claims = (0..8).map(|_| {
        let ledger = ledger.clone();

        tokio::spawn(async move {
            ledger
                .claim(SCOPE.to_owned(), b"enrollment body", stale_now)
                .await
                .unwrap()
        })
    });
    let mut owners = 0;
    let mut in_progress = 0;

    for claim in claims {
        match claim.await.unwrap() {
            Claim::Owned(_) => owners += 1,
            Claim::InProgress => in_progress += 1,
            Claim::Answered(..) => panic!("unexpected answered claim"),
        }
    }

    assert_eq!(owners, 1);
    assert_eq!(in_progress, 7);
}

#[tokio::test]
async fn a_completed_key_answers_a_retry_with_the_same_body() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let (ledger, _) = ledger(1);
    let first = owned(&ledger, b"enrollment body", NOW).await;

    ledger.complete(first, &response()).await;

    let retry = ledger
        .claim(SCOPE.to_owned(), b"enrollment body", NOW + 1)
        .await
        .unwrap();

    assert!(matches!(retry, Claim::Answered(_, answer) if answer == response()));
}

#[tokio::test]
async fn another_body_under_the_key_conflicts_whether_answered_or_not() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let (ledger, _) = ledger(1);
    let first = owned(&ledger, b"enrollment body", NOW).await;

    let while_working = ledger.claim(SCOPE.to_owned(), b"another body", NOW).await;

    ledger.complete(first, &response()).await;

    let after = ledger.claim(SCOPE.to_owned(), b"another body", NOW).await;

    assert!(matches!(
        while_working,
        Err(ApiErrorKind::IdempotencyKeyReused)
    ));
    assert!(matches!(after, Err(ApiErrorKind::IdempotencyKeyReused)));
}

#[tokio::test]
async fn a_released_key_can_be_claimed_again() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let (ledger, _) = ledger(1);
    let first = owned(&ledger, b"enrollment body", NOW).await;

    ledger.release(first).await;

    owned(&ledger, b"enrollment body", NOW + 1).await;
}

#[tokio::test]
async fn an_abandoned_reservation_is_taken_over_only_once_stale() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let (ledger, _) = ledger(1);
    let _abandoned = owned(&ledger, b"enrollment body", NOW).await;

    let early = ledger
        .claim(
            SCOPE.to_owned(),
            b"enrollment body",
            NOW + RESERVATION_STALE_SECONDS - 1,
        )
        .await
        .unwrap();
    let late = ledger
        .claim(
            SCOPE.to_owned(),
            b"enrollment body",
            NOW + RESERVATION_STALE_SECONDS,
        )
        .await
        .unwrap();
    let after_takeover = ledger
        .claim(
            SCOPE.to_owned(),
            b"enrollment body",
            NOW + RESERVATION_STALE_SECONDS + 1,
        )
        .await
        .unwrap();

    assert!(matches!(early, Claim::InProgress));
    assert!(matches!(late, Claim::Owned(_)));
    assert!(matches!(after_takeover, Claim::InProgress));
}

#[tokio::test]
async fn a_taken_over_answer_is_replaced_by_the_new_one() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let (ledger, _) = ledger(1);
    let first = owned(&ledger, b"enrollment body", NOW).await;

    ledger.complete(first, &response()).await;

    let Claim::Answered(again, _) = ledger
        .claim(SCOPE.to_owned(), b"enrollment body", NOW)
        .await
        .unwrap()
    else {
        panic!("expected the stored answer");
    };
    let Claim::Owned(again) = ledger
        .take_over::<EnrollmentResponseJson>(again, NOW)
        .await
        .unwrap()
    else {
        panic!("expected atomic take-over to succeed");
    };

    let while_redoing = ledger
        .claim(SCOPE.to_owned(), b"enrollment body", NOW)
        .await
        .unwrap();
    let fresh = EnrollmentResponseJson {
        user_id: Some("another user".to_owned()),
        ..response()
    };

    ledger.complete(again, &fresh).await;

    let retry = ledger
        .claim(SCOPE.to_owned(), b"enrollment body", NOW)
        .await
        .unwrap();

    assert!(matches!(while_redoing, Claim::InProgress));
    assert!(matches!(retry, Claim::Answered(_, answer) if answer == fresh));
}

#[tokio::test]
async fn a_stale_revision_on_take_over_returns_in_progress() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let (ledger, _) = ledger(1);
    let first = owned(&ledger, b"enrollment body", NOW).await;

    ledger.complete(first, &response()).await;

    let Claim::Answered(caller_a, _) = ledger
        .claim(SCOPE.to_owned(), b"enrollment body", NOW)
        .await
        .unwrap()
    else {
        panic!("expected the stored answer");
    };
    let Claim::Answered(caller_b, _) = ledger
        .claim(SCOPE.to_owned(), b"enrollment body", NOW)
        .await
        .unwrap()
    else {
        panic!("expected the stored answer");
    };

    let first_take = ledger
        .take_over::<EnrollmentResponseJson>(caller_a, NOW)
        .await
        .unwrap();
    let second_take = ledger
        .take_over::<EnrollmentResponseJson>(caller_b, NOW)
        .await
        .unwrap();

    assert!(matches!(first_take, Claim::Owned(_)));
    assert!(matches!(second_take, Claim::InProgress));
}

#[tokio::test]
async fn an_entry_of_an_older_gateway_is_still_read() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let (ledger, store) = ledger(1);
    let digest = ledger.digest(b"enrollment body").unwrap();
    let old = serde_json::json!({
        "requestDigest": digest,
        "response": response(),
    });

    store
        .remember(SCOPE, serde_json::to_vec(&old).unwrap())
        .await
        .unwrap();

    let retry = ledger
        .claim(SCOPE.to_owned(), b"enrollment body", NOW)
        .await
        .unwrap();

    assert!(matches!(retry, Claim::Answered(_, answer) if answer == response()));
}

#[tokio::test]
async fn the_stored_digest_is_keyed_and_leaks_no_plain_hash() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let first = ledger(1).0.digest(b"enrollment body").unwrap();
    let second = ledger(2).0.digest(b"enrollment body").unwrap();

    assert_ne!(first, second);
    assert!(!first.contains(&base64_sha256(b"enrollment body")));
}

#[tokio::test]
async fn an_entry_with_a_plain_digest_conflicts_without_failing() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let (ledger, store) = ledger(1);
    let old = serde_json::json!({
        "requestDigest": base64_sha256(b"enrollment body"),
        "response": response(),
    });

    store
        .remember(SCOPE, serde_json::to_vec(&old).unwrap())
        .await
        .unwrap();

    let retry = ledger
        .claim(SCOPE.to_owned(), b"enrollment body", NOW)
        .await;

    assert!(matches!(retry, Err(ApiErrorKind::IdempotencyKeyReused)));
}

fn base64_sha256(body: &[u8]) -> String {
    use base64::Engine as _;
    use sha2::Digest as _;

    base64::engine::general_purpose::STANDARD.encode(sha2::Sha256::digest(body))
}

#[test]
fn scopes_isolate_tenants_terminals_and_keys() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let key_a = Uuid::from_u128(1);
    let key_b = Uuid::from_u128(2);
    let first = TerminalRecord {
        id: Uuid::from_u128(10),
        tenant_id: Uuid::from_u128(100),
        can_enroll: true,
    };
    let other_terminal = TerminalRecord {
        id: Uuid::from_u128(11),
        tenant_id: Uuid::from_u128(100),
        can_enroll: true,
    };
    let other_tenant = TerminalRecord {
        id: Uuid::from_u128(10),
        tenant_id: Uuid::from_u128(200),
        can_enroll: true,
    };
    let scope = EnrollmentLedger::scope(&first, key_a);
    let bank = EnrollmentLedger::bank_scope(first.tenant_id, key_a);

    assert!(scope.starts_with(TERMINAL_SCOPE_PREFIX));
    assert!(bank.starts_with(BANK_SCOPE_PREFIX));
    assert_ne!(scope, bank);
    assert_ne!(scope, EnrollmentLedger::scope(&other_terminal, key_a));
    assert_ne!(scope, EnrollmentLedger::scope(&other_tenant, key_a));
    assert_ne!(scope, EnrollmentLedger::scope(&first, key_b));
}

#[tokio::test]
async fn a_legacy_pending_reservation_without_timestamp_is_taken_over() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let (ledger, store) = ledger(1);
    let digest = ledger.digest(b"enrollment body").unwrap();
    let pending = serde_json::json!({
        "requestDigest": digest,
    });

    store
        .remember(SCOPE, serde_json::to_vec(&pending).unwrap())
        .await
        .unwrap();

    let claimed = ledger
        .claim(SCOPE.to_owned(), b"enrollment body", NOW)
        .await
        .unwrap();

    assert!(matches!(claimed, Claim::Owned(_)));
}

#[tokio::test]
async fn clock_rollback_does_not_take_over_an_active_reservation() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let (ledger, _) = ledger(1);
    let _active = owned(&ledger, b"enrollment body", NOW).await;
    let rolled_back = ledger
        .claim(SCOPE.to_owned(), b"enrollment body", NOW - 60)
        .await
        .unwrap();

    assert!(matches!(rolled_back, Claim::InProgress));
}

#[tokio::test]
async fn a_corrupted_store_entry_fails_closed_as_temporarily_unavailable() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let (ledger, store) = ledger(1);

    store.remember(SCOPE, b"not json".to_vec()).await.unwrap();

    let outcome = ledger
        .claim(SCOPE.to_owned(), b"enrollment body", NOW)
        .await;

    assert!(matches!(outcome, Err(ApiErrorKind::TemporarilyUnavailable)));
}

#[tokio::test]
async fn an_idempotency_store_outage_fails_closed_on_claim_and_take_over() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let key = DigestKey::from_bytes((0_u8..32).collect()).unwrap();
    let digest = key.digest(b"body").unwrap();
    let ledger = EnrollmentLedger::new(Arc::new(FailingIdempotencyStore), key);
    let claimed = ledger.claim(SCOPE.to_owned(), b"body", NOW).await;
    let taken = ledger
        .take_over::<EnrollmentResponseJson>(
            Reservation {
                scope: SCOPE.to_owned(),
                digest,
                revision: None,
            },
            NOW,
        )
        .await;

    assert!(matches!(claimed, Err(ApiErrorKind::TemporarilyUnavailable)));
    assert!(matches!(taken, Err(ApiErrorKind::TemporarilyUnavailable)));
}
