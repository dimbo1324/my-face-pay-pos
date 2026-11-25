use super::DOWN;
use super::Database;
use super::STUCK_INDEX_DOWN;
use super::STUCK_INDEX_UP;
use super::UP;
use super::now_unix;
use super::window;
use facepay_platform::testing::TestLogging;
use facepay_store::PaymentStatus;
use facepay_store::PaymentStore;
use facepay_store::PaymentUpdate;
use facepay_store::StuckPayments;
use sqlx::Row;
use std::collections::HashSet;
use std::sync::Arc;
use uuid::Uuid;

#[tokio::test]
async fn the_migration_applies_reverts_and_applies_again() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let database = Database::start().await;
    let added = [
        "reconcile_attempts",
        "reconcile_next_at",
        "reconcile_given_up_at",
    ];

    for column in added {
        assert!(
            database.columns().await.contains(column),
            "{column} after up"
        );
    }

    sqlx::raw_sql(DOWN)
        .execute(&database.pool)
        .await
        .expect("down applies");

    for column in added {
        assert!(
            !database.columns().await.contains(column),
            "{column} after down"
        );
    }

    sqlx::raw_sql(UP)
        .execute(&database.pool)
        .await
        .expect("up applies again");

    for column in added {
        assert!(
            database.columns().await.contains(column),
            "{column} after up again"
        );
    }
}

#[tokio::test]
async fn concurrent_claims_never_hand_out_one_payment_twice() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let database = Database::start().await;
    let mut expected = HashSet::new();

    for index in 0..12 {
        expected.insert(database.admit(&format!("k{index}")).await);
    }

    let later = now_unix() + 3_600;
    let mut tasks = Vec::new();

    for _ in 0..6 {
        let store = Arc::clone(&database.store);

        tasks.push(tokio::spawn(async move {
            store
                .claim_unresolved(&window(later, 5))
                .await
                .expect("claim")
        }));
    }

    let mut claimed = Vec::new();

    for task in tasks {
        claimed.extend(task.await.unwrap());
    }

    claimed.extend(
        database
            .store
            .claim_unresolved(&window(later, 100))
            .await
            .expect("claim"),
    );

    let ids: Vec<Uuid> = claimed.iter().map(|item| item.record.id).collect();
    let unique: HashSet<Uuid> = ids.iter().copied().collect();

    assert_eq!(ids.len(), unique.len(), "no payment was handed out twice");
    assert_eq!(
        unique, expected,
        "every payment was handed out exactly once"
    );
    assert!(claimed.iter().all(|item| item.attempts == 1));
}

#[tokio::test]
async fn a_claim_leases_counts_and_respects_grace_and_limit() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let database = Database::start().await;

    for index in 0..3 {
        database.admit(&format!("k{index}")).await;
    }

    let now = now_unix();

    assert_eq!(
        database
            .store
            .claim_unresolved(&window(now, 10))
            .await
            .unwrap()
            .len(),
        0,
        "just created: inside the grace period"
    );

    let later = now + 3_600;
    let first = database
        .store
        .claim_unresolved(&window(later, 2))
        .await
        .unwrap();

    assert_eq!(first.len(), 2);
    assert!(first.iter().all(|item| item.attempts == 1));

    let rest = database
        .store
        .claim_unresolved(&window(later, 10))
        .await
        .unwrap();

    assert_eq!(rest.len(), 1);

    let after_lease = database
        .store
        .claim_unresolved(&window(later + 301, 10))
        .await
        .unwrap();

    assert_eq!(after_lease.len(), 3);
    assert!(after_lease.iter().all(|item| item.attempts == 2));

    let exhausted = database
        .store
        .claim_unresolved(&window(later + 1_000, 10))
        .await
        .unwrap();

    assert_eq!(exhausted.len(), 0, "max attempts reached");
}

#[tokio::test]
async fn giving_up_marks_each_payment_once_and_keeps_its_status() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let database = Database::start().await;
    let id = database.admit("k").await;
    let later = now_unix() + 3_600;

    database
        .store
        .claim_unresolved(&window(later, 10))
        .await
        .unwrap();
    database
        .store
        .claim_unresolved(&window(later + 301, 10))
        .await
        .unwrap();

    assert_eq!(
        database
            .store
            .give_up_unresolved(&window(later + 400, 10))
            .await
            .unwrap()
            .len(),
        0,
        "the last attempt is still leased"
    );

    let concurrent = {
        let first = Arc::clone(&database.store);
        let second = Arc::clone(&database.store);
        let at = window(later + 700, 10);

        let (a, b) = tokio::join!(
            async move { first.give_up_unresolved(&at).await.unwrap() },
            async move { second.give_up_unresolved(&at).await.unwrap() },
        );

        [a, b].concat()
    };

    assert_eq!(concurrent.len(), 1, "exactly one caller reports it");
    assert_eq!(concurrent[0].record.id, id);
    assert_eq!(concurrent[0].record.status, PaymentStatus::Pending);
    assert_eq!(
        database
            .store
            .give_up_unresolved(&window(later + 800, 10))
            .await
            .unwrap()
            .len(),
        0
    );
    assert_eq!(
        database
            .store
            .claim_unresolved(&window(later + 5_000, 10))
            .await
            .unwrap()
            .len(),
        0
    );
}

#[tokio::test]
async fn the_age_counts_from_entering_the_status_and_one_query_precedes_giving_up() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let database = Database::start().await;
    let id = database.admit("k").await;

    database
        .store
        .transition(database.tenant, id, &PaymentUpdate::approved(None))
        .await
        .unwrap()
        .expect("pending becomes approved");
    database
        .store
        .transition(database.tenant, id, &PaymentUpdate::void_unknown())
        .await
        .unwrap()
        .expect("approved becomes void_unknown");

    sqlx::query("UPDATE payments SET created_at = now() - interval '3 days' WHERE id = $1")
        .bind(id)
        .execute(&database.pool)
        .await
        .expect_err("the creation time stays immutable");

    let soon = now_unix() + 3_600;

    assert_eq!(
        database
            .store
            .give_up_unresolved(&window(soon, 10))
            .await
            .unwrap()
            .len(),
        0
    );

    let outage = now_unix() + 3 * 86_400;

    assert_eq!(
        database
            .store
            .give_up_unresolved(&window(outage, 10))
            .await
            .unwrap()
            .len(),
        0,
        "an old status that was never queried is not given up"
    );

    let claimed = database
        .store
        .claim_unresolved(&window(outage, 10))
        .await
        .unwrap();

    assert_eq!(claimed.len(), 1);
    assert_eq!(claimed[0].record.status, PaymentStatus::VoidUnknown);
    assert_eq!(
        database
            .store
            .give_up_unresolved(&window(outage + 400, 10))
            .await
            .unwrap()
            .len(),
        1,
        "after the query and the lease the age decides"
    );
}

#[tokio::test]
async fn a_status_change_resets_the_bookkeeping_and_settled_payments_are_not_claimed() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let database = Database::start().await;
    let id = database.admit("k").await;
    let later = now_unix() + 3_600;

    database
        .store
        .claim_unresolved(&window(later, 10))
        .await
        .unwrap();
    database
        .store
        .transition(database.tenant, id, &PaymentUpdate::unknown())
        .await
        .unwrap()
        .expect("pending becomes unknown");

    let attempts: i32 = sqlx::query("SELECT reconcile_attempts FROM payments WHERE id = $1")
        .bind(id)
        .fetch_one(&database.pool)
        .await
        .unwrap()
        .get(0);

    assert_eq!(attempts, 0);

    database
        .store
        .transition(
            database.tenant,
            id,
            &PaymentUpdate::approved(Some("ref".to_owned())),
        )
        .await
        .unwrap()
        .expect("unknown becomes approved");

    assert_eq!(
        database
            .store
            .claim_unresolved(&window(later + 10_000, 10))
            .await
            .unwrap()
            .len(),
        0
    );
    assert_eq!(
        database
            .store
            .give_up_unresolved(&window(later + 10_000, 10))
            .await
            .unwrap()
            .len(),
        0
    );
}

async fn indexes(database: &Database) -> HashSet<String> {
    sqlx::query("SELECT indexname::text AS name FROM pg_indexes WHERE tablename = 'payments'")
        .fetch_all(&database.pool)
        .await
        .unwrap()
        .iter()
        .map(|row| row.get("name"))
        .collect()
}

#[tokio::test]
async fn the_stuck_count_reads_an_index_by_updated_at_and_the_migration_reverts() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let database = Database::start().await;
    let present = indexes(&database).await;

    assert!(present.contains("payments_stuck_idx"));
    assert!(!present.contains("payments_unresolved_idx"));

    let mut connection = database.pool.acquire().await.unwrap();

    sqlx::query("SET enable_seqscan = off")
        .execute(&mut *connection)
        .await
        .unwrap();

    let plan: Vec<String> = sqlx::query(
        "EXPLAIN SELECT status, COUNT(*) AS stuck FROM payments \
         WHERE status IN ('pending', 'unknown', 'void_unknown') AND updated_at <= now() \
         GROUP BY status",
    )
    .fetch_all(&mut *connection)
    .await
    .unwrap()
    .iter()
    .map(|row| row.get(0))
    .collect();

    drop(connection);

    assert!(
        plan.iter().any(|line| line.contains("payments_stuck_idx")),
        "{plan:#?}"
    );

    sqlx::raw_sql(STUCK_INDEX_DOWN)
        .execute(&database.pool)
        .await
        .expect("down applies");

    let reverted = indexes(&database).await;

    assert!(reverted.contains("payments_unresolved_idx"));
    assert!(!reverted.contains("payments_stuck_idx"));

    sqlx::raw_sql(STUCK_INDEX_UP)
        .execute(&database.pool)
        .await
        .expect("up applies again");
}

#[tokio::test]
async fn stuck_payments_are_counted_per_uncertain_status_past_the_moment() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let database = Database::start().await;

    database.admit("stuck-pending").await;

    let unknown = database.admit("stuck-unknown").await;
    let approved = database.admit("settled").await;

    database
        .store
        .transition(database.tenant, unknown, &PaymentUpdate::unknown())
        .await
        .unwrap()
        .expect("pending may become unknown");
    database
        .store
        .transition(
            database.tenant,
            approved,
            &PaymentUpdate::approved(Some("ref".to_owned())),
        )
        .await
        .unwrap()
        .expect("pending may become approved");

    let later = database
        .store
        .count_stuck(now_unix() + 3_600)
        .await
        .unwrap();
    let earlier = database
        .store
        .count_stuck(now_unix() - 3_600)
        .await
        .unwrap();

    assert_eq!(
        (later.pending, later.unknown, later.void_unknown),
        (1, 1, 0)
    );
    assert_eq!(earlier, StuckPayments::default());
}
