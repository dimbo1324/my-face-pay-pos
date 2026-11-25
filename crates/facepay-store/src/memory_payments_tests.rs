#[path = "memory_payments_state_tests.rs"]
mod state;

use super::*;
use crate::Currency;
use facepay_platform::testing::TestLogging;
use std::sync::Arc;
use std::sync::atomic::AtomicI64;
use std::sync::atomic::Ordering;

const WINDOW: ReconcileWindow = ReconcileWindow {
    now_unix: 1_000,
    grace_secs: 60,
    retry_after_secs: 300,
    max_attempts: 2,
    max_age_secs: 10_000,
    limit: 10,
};

fn store_at(now: &Arc<AtomicI64>) -> InMemoryPaymentStore {
    let now = Arc::clone(now);

    InMemoryPaymentStore::new(Arc::new(move || now.load(Ordering::SeqCst)))
}

fn sale(key: &str) -> NewPayment {
    NewPayment {
        id: Uuid::new_v4(),
        tenant_id: Uuid::nil(),
        terminal_id: Uuid::nil(),
        user_id: Uuid::nil(),
        idempotency_key: key.to_owned(),
        request_hash: "0".repeat(64),
        amount_minor: 100,
        currency: Currency::Uyu,
        merchant_reference: None,
        trace: None,
    }
}

async fn admitted(
    store: &InMemoryPaymentStore,
    key: &str,
) -> Uuid {
    let payment = sale(key);

    store.admit(&payment).await.expect("admit");

    payment.id
}

#[tokio::test]
async fn a_claim_leases_the_payment_and_counts_the_attempt() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let now = Arc::new(AtomicI64::new(0));
    let store = store_at(&now);
    let id = admitted(&store, "a").await;

    now.store(1_000, Ordering::SeqCst);

    let first = store.claim_unresolved(&WINDOW).await.expect("claim");
    let second = store.claim_unresolved(&WINDOW).await.expect("claim");

    assert_eq!(first.len(), 1);
    assert_eq!(first[0].record.id, id);
    assert_eq!(first[0].attempts, 1);
    assert_eq!(second.len(), 0, "a leased payment is not offered twice");
}

#[tokio::test]
async fn a_payment_inside_the_grace_period_is_left_alone() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let now = Arc::new(AtomicI64::new(970));
    let store = store_at(&now);

    admitted(&store, "a").await;

    assert_eq!(
        store.claim_unresolved(&WINDOW).await.expect("claim").len(),
        0
    );
}

#[tokio::test]
async fn the_lease_expires_and_the_attempts_run_out() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let now = Arc::new(AtomicI64::new(0));
    let store = store_at(&now);

    admitted(&store, "a").await;

    let later = |now_unix: i64| ReconcileWindow { now_unix, ..WINDOW };

    assert_eq!(
        store
            .claim_unresolved(&later(1_000))
            .await
            .expect("claim")
            .len(),
        1
    );
    assert_eq!(
        store
            .claim_unresolved(&later(1_301))
            .await
            .expect("claim")
            .len(),
        1
    );
    assert_eq!(
        store
            .claim_unresolved(&later(2_000))
            .await
            .expect("claim")
            .len(),
        0
    );
}

#[tokio::test]
async fn giving_up_happens_once_and_only_when_the_lease_is_over() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let now = Arc::new(AtomicI64::new(0));
    let store = store_at(&now);
    let id = admitted(&store, "a").await;
    let at = |now_unix: i64| ReconcileWindow { now_unix, ..WINDOW };

    store.claim_unresolved(&at(1_000)).await.expect("claim");
    store.claim_unresolved(&at(1_301)).await.expect("claim");

    assert_eq!(
        store
            .give_up_unresolved(&at(1_400))
            .await
            .expect("give up")
            .len(),
        0,
        "the last attempt may still be running"
    );

    let given_up = store.give_up_unresolved(&at(1_700)).await.expect("give up");

    assert_eq!(given_up.len(), 1);
    assert_eq!(given_up[0].record.id, id);
    assert_eq!(given_up[0].record.status, PaymentStatus::Pending);
    assert_eq!(
        store
            .give_up_unresolved(&at(1_800))
            .await
            .expect("give up")
            .len(),
        0
    );
    assert_eq!(
        store
            .claim_unresolved(&at(5_000))
            .await
            .expect("claim")
            .len(),
        0
    );
}

#[tokio::test]
async fn an_old_payment_is_asked_about_once_before_it_is_given_up() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let now = Arc::new(AtomicI64::new(0));
    let store = store_at(&now);

    admitted(&store, "a").await;

    let old = ReconcileWindow {
        now_unix: 20_000,
        ..WINDOW
    };

    assert_eq!(
        store.give_up_unresolved(&old).await.expect("give up").len(),
        0
    );

    let claimed = store.claim_unresolved(&old).await.expect("claim");

    assert_eq!(claimed.len(), 1);
    assert_eq!(claimed[0].attempts, 1);
    assert_eq!(
        store.give_up_unresolved(&old).await.expect("give up").len(),
        0
    );

    let later = ReconcileWindow {
        now_unix: 20_000 + 301,
        ..WINDOW
    };

    assert_eq!(
        store.claim_unresolved(&later).await.expect("claim").len(),
        0
    );
    assert_eq!(
        store
            .give_up_unresolved(&later)
            .await
            .expect("give up")
            .len(),
        1
    );
}

#[tokio::test]
async fn the_age_counts_from_entering_the_unresolved_status() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let now = Arc::new(AtomicI64::new(0));
    let store = store_at(&now);
    let id = admitted(&store, "a").await;

    now.store(100, Ordering::SeqCst);
    store
        .transition(Uuid::nil(), id, &PaymentUpdate::approved(None))
        .await
        .expect("approve")
        .expect("moved");

    now.store(50_000, Ordering::SeqCst);
    store
        .transition(Uuid::nil(), id, &PaymentUpdate::void_unknown())
        .await
        .expect("void unknown")
        .expect("moved");

    let window = ReconcileWindow {
        now_unix: 50_000 + 61,
        ..WINDOW
    };

    assert_eq!(
        store
            .give_up_unresolved(&window)
            .await
            .expect("give up")
            .len(),
        0
    );

    let claimed = store.claim_unresolved(&window).await.expect("claim");

    assert_eq!(claimed.len(), 1);
    assert_eq!(claimed[0].record.status, PaymentStatus::VoidUnknown);

    let aged = ReconcileWindow {
        now_unix: 50_000 + 10_000 + 301,
        ..WINDOW
    };

    assert_eq!(
        store
            .give_up_unresolved(&aged)
            .await
            .expect("give up")
            .len(),
        1
    );
}

#[tokio::test]
async fn settled_payments_are_never_offered() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let now = Arc::new(AtomicI64::new(0));
    let store = store_at(&now);
    let id = admitted(&store, "a").await;

    store
        .transition(
            Uuid::nil(),
            id,
            &PaymentUpdate::approved(Some("ref".to_owned())),
        )
        .await
        .expect("transition")
        .expect("moved");

    let old = ReconcileWindow {
        now_unix: 20_000,
        ..WINDOW
    };

    assert_eq!(store.claim_unresolved(&old).await.expect("claim").len(), 0);
    assert_eq!(
        store.give_up_unresolved(&old).await.expect("give up").len(),
        0
    );
}

#[tokio::test]
async fn a_status_change_starts_the_bookkeeping_over() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let now = Arc::new(AtomicI64::new(0));
    let store = store_at(&now);
    let id = admitted(&store, "a").await;

    store.claim_unresolved(&WINDOW).await.expect("claim");
    store
        .transition(Uuid::nil(), id, &PaymentUpdate::unknown())
        .await
        .expect("transition")
        .expect("moved");

    now.store(1_000, Ordering::SeqCst);

    let claimed = store.claim_unresolved(&WINDOW).await.expect("claim");

    assert_eq!(claimed.len(), 1);
    assert_eq!(claimed[0].attempts, 1);
}

#[tokio::test]
async fn the_batch_limit_is_respected() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let now = Arc::new(AtomicI64::new(0));
    let store = store_at(&now);

    for key in ["a", "b", "c"] {
        admitted(&store, key).await;
    }

    let window = ReconcileWindow { limit: 2, ..WINDOW };

    assert_eq!(
        store.claim_unresolved(&window).await.expect("claim").len(),
        2
    );
    assert_eq!(
        store.claim_unresolved(&window).await.expect("claim").len(),
        1
    );
}

#[tokio::test]
async fn claim_unresolved_honours_exact_grace_and_lease_boundaries() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let now = Arc::new(AtomicI64::new(940));
    let store = store_at(&now);

    admitted(&store, "edge").await;

    let at = |now_unix: i64| ReconcileWindow { now_unix, ..WINDOW };

    assert_eq!(store.claim_unresolved(&at(999)).await.unwrap().len(), 0);
    assert_eq!(store.claim_unresolved(&at(1_000)).await.unwrap().len(), 1);
    assert_eq!(store.claim_unresolved(&at(1_299)).await.unwrap().len(), 0);
    assert_eq!(store.claim_unresolved(&at(1_300)).await.unwrap().len(), 1);
}
