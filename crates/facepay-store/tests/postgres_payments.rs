//! The payment store on a real PostgreSQL in Docker: the reconciliation migration, the
//! atomic claim and the immutability trigger. Needs a running Docker daemon.

// Test code: panicking is how a failure is reported.
#![allow(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

use facepay_platform::testing::TestLogging;
use facepay_store::Admission;
use facepay_store::Currency;
use facepay_store::NewPayment;
use facepay_store::PaymentStatus;
use facepay_store::PaymentStore;
use facepay_store::PaymentUpdate;
use facepay_store::PostgresDirectory;
use facepay_store::ReconcileWindow;
use facepay_store::Stan;
use facepay_store::Trace;
use facepay_store::TraceAllocator;
use sqlx::PgPool;
use sqlx::Row;
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;
use std::time::SystemTime;
use testcontainers::ContainerAsync;
use testcontainers::GenericImage;
use testcontainers::ImageExt;
use testcontainers::core::IntoContainerPort;
use testcontainers::core::WaitFor;
use testcontainers::runners::AsyncRunner;
use uuid::Uuid;

const DOWN: &str =
    include_str!("../../../db/migrations/20261109110000_payment_reconciliation.down.sql");
const UP: &str =
    include_str!("../../../db/migrations/20261109110000_payment_reconciliation.up.sql");
const TRACE_DOWN: &str =
    include_str!("../../../db/migrations/20261116120000_payment_trace.down.sql");
const TRACE_UP: &str = include_str!("../../../db/migrations/20261116120000_payment_trace.up.sql");
const MACHINE_DOWN: &str =
    include_str!("../../../db/migrations/20261109130000_payments_state_machine.down.sql");
const MACHINE_UP: &str =
    include_str!("../../../db/migrations/20261109130000_payments_state_machine.up.sql");
const VOID_PATH_DOWN: &str = include_str!(
    "../../../db/migrations/20261121100000_payments_void_through_void_unknown.down.sql"
);
const VOID_PATH_UP: &str =
    include_str!("../../../db/migrations/20261121100000_payments_void_through_void_unknown.up.sql");
const STUCK_INDEX_DOWN: &str =
    include_str!("../../../db/migrations/20261121100100_payments_stuck_index.down.sql");
const STUCK_INDEX_UP: &str =
    include_str!("../../../db/migrations/20261121100100_payments_stuck_index.up.sql");

struct Database {
    _container: ContainerAsync<GenericImage>,
    pool: PgPool,
    store: Arc<PostgresDirectory>,
    tenant: Uuid,
    terminal: Uuid,
    user: Uuid,
}

impl Database {
    async fn start() -> Self {
        let container = GenericImage::new("postgres", "18.6-alpine")
            .with_exposed_port(5432.tcp())
            .with_wait_for(WaitFor::message_on_stderr(
                "database system is ready to accept connections",
            ))
            .with_env_var("POSTGRES_PASSWORD", "test")
            .start()
            .await
            .expect("PostgreSQL starts");
        let url = format!(
            "postgres://postgres:test@127.0.0.1:{}/postgres",
            container.get_host_port_ipv4(5432.tcp()).await.unwrap()
        );
        let pool = Self::connect(&url).await;

        sqlx::migrate!("../../db/migrations")
            .run(&pool)
            .await
            .expect("migrations apply");

        let tenant: Uuid = sqlx::query(
            "INSERT INTO tenants (name, show_display_name) VALUES ('Demo', true) RETURNING id",
        )
        .fetch_one(&pool)
        .await
        .unwrap()
        .get("id");
        let terminal: Uuid = sqlx::query(
            "INSERT INTO terminals (tenant_id, name, certificate_fingerprint) \
             VALUES ($1, 'till', $2) RETURNING id",
        )
        .bind(tenant)
        .bind("a".repeat(64))
        .fetch_one(&pool)
        .await
        .unwrap()
        .get("id");
        let user: Uuid = sqlx::query("INSERT INTO users (tenant_id) VALUES ($1) RETURNING id")
            .bind(tenant)
            .fetch_one(&pool)
            .await
            .unwrap()
            .get("id");

        Self {
            _container: container,
            store: Arc::new(PostgresDirectory::from_pool(pool.clone())),
            pool,
            tenant,
            terminal,
            user,
        }
    }

    async fn connect(url: &str) -> PgPool {
        for _ in 0..120 {
            if let Ok(pool) = PgPool::connect(url).await {
                return pool;
            }

            tokio::time::sleep(Duration::from_millis(500)).await;
        }

        panic!("PostgreSQL never became ready");
    }

    async fn admit(
        &self,
        key: &str,
    ) -> Uuid {
        let payment = NewPayment {
            id: Uuid::new_v4(),
            tenant_id: self.tenant,
            terminal_id: self.terminal,
            user_id: self.user,
            idempotency_key: key.to_owned(),
            request_hash: "0".repeat(64),
            amount_minor: 1_000,
            currency: Currency::Uyu,
            merchant_reference: None,
            trace: None,
        };

        assert!(matches!(
            self.store.admit(&payment).await.expect("admit"),
            Admission::Created(_)
        ));

        payment.id
    }

    async fn insert_raw(
        &self,
        key: &str,
        status: &str,
    ) -> Result<Uuid, sqlx::Error> {
        let id = Uuid::new_v4();

        sqlx::query(
            "INSERT INTO payments (id, tenant_id, terminal_id, user_id, idempotency_key, \
             request_hash, amount_minor, currency, status) \
             VALUES ($1, $2, $3, $4, $5, $6, 1000, 'UYU', $7)",
        )
        .bind(id)
        .bind(self.tenant)
        .bind(self.terminal)
        .bind(self.user)
        .bind(key)
        .bind("0".repeat(64))
        .bind(status)
        .execute(&self.pool)
        .await?;

        Ok(id)
    }

    async fn set_status(
        &self,
        id: Uuid,
        status: &str,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            "UPDATE payments SET status = $2, \
             reason = CASE WHEN $2 = 'declined' THEN 'not_permitted' END WHERE id = $1",
        )
        .bind(id)
        .bind(status)
        .execute(&self.pool)
        .await
        .map(|_| ())
    }

    async fn columns(&self) -> HashSet<String> {
        sqlx::query(
            "SELECT column_name::text AS name FROM information_schema.columns \
             WHERE table_name = 'payments'",
        )
        .fetch_all(&self.pool)
        .await
        .unwrap()
        .into_iter()
        .map(|row| row.get("name"))
        .collect()
    }
}

fn now_unix() -> i64 {
    i64::try_from(
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_secs(),
    )
    .unwrap()
}

fn window(
    now_unix: i64,
    limit: u32,
) -> ReconcileWindow {
    ReconcileWindow {
        now_unix,
        grace_secs: 60,
        retry_after_secs: 300,
        max_attempts: 2,
        max_age_secs: 86_400,
        limit,
    }
}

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

#[tokio::test]
async fn every_registered_currency_is_stored_and_a_malformed_code_is_not() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let database = Database::start().await;

    for (index, currency) in Currency::ALL.iter().enumerate() {
        let payment = NewPayment {
            id: Uuid::new_v4(),
            tenant_id: database.tenant,
            terminal_id: database.terminal,
            user_id: database.user,
            idempotency_key: format!("currency-{index}"),
            request_hash: "0".repeat(64),
            amount_minor: 1_000,
            currency: *currency,
            merchant_reference: None,
            trace: None,
        };

        assert!(matches!(
            database.store.admit(&payment).await.expect("admit"),
            Admission::Created(_)
        ));

        let stored = database
            .store
            .payment(database.tenant, payment.id)
            .await
            .expect("read")
            .expect("the payment exists");

        assert_eq!(stored.currency, *currency);
    }

    for malformed in ["rub", "RU", "RUBL", "1UB"] {
        let result = sqlx::query(
            "INSERT INTO payments (id, tenant_id, terminal_id, user_id, idempotency_key,              request_hash, amount_minor, currency) VALUES ($1, $2, $3, $4, $5, $6, 1000, $7)",
        )
        .bind(Uuid::new_v4())
        .bind(database.tenant)
        .bind(database.terminal)
        .bind(database.user)
        .bind(format!("malformed-{malformed}"))
        .bind("0".repeat(64))
        .bind(malformed)
        .execute(&database.pool)
        .await;

        assert!(result.is_err(), "`{malformed}` must be rejected");
    }
}

#[tokio::test]
async fn the_guard_still_protects_identity_and_money_and_forbids_deletes() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let database = Database::start().await;
    let id = database.admit("k").await;

    for statement in [
        "UPDATE payments SET amount_minor = 1 WHERE id = $1",
        "UPDATE payments SET currency = 'USD' WHERE id = $1",
        "UPDATE payments SET idempotency_key = 'other' WHERE id = $1",
        "UPDATE payments SET created_at = now() - interval '1 day' WHERE id = $1",
        "DELETE FROM payments WHERE id = $1",
    ] {
        let result = sqlx::query(statement)
            .bind(id)
            .execute(&database.pool)
            .await;

        assert!(result.is_err(), "`{statement}` must be rejected");
    }

    sqlx::query(
        "UPDATE payments SET reconcile_attempts = 3, reconcile_next_at = now(), \
         reconcile_given_up_at = now() WHERE id = $1",
    )
    .bind(id)
    .execute(&database.pool)
    .await
    .expect("the bookkeeping columns stay writable");

    assert!(
        sqlx::query("UPDATE payments SET reconcile_attempts = -1 WHERE id = $1")
            .bind(id)
            .execute(&database.pool)
            .await
            .is_err(),
        "the attempt counter cannot go negative"
    );
}

#[tokio::test]
async fn the_database_enforces_the_status_machine() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let database = Database::start().await;

    for status in ["approved", "declined", "unknown", "void_unknown", "voided"] {
        assert!(
            database
                .insert_raw(&format!("direct-{status}"), status)
                .await
                .is_err(),
            "a row cannot be inserted as {status}"
        );
    }

    let allowed: [(&str, &[&str]); 4] = [
        ("pending", &["approved", "declined", "unknown"]),
        ("unknown", &["approved", "declined"]),
        ("approved", &["void_unknown"]),
        ("void_unknown", &["voided", "approved"]),
    ];
    let all = [
        "pending",
        "approved",
        "declined",
        "unknown",
        "void_unknown",
        "voided",
    ];
    let mut count = 0;

    for from in all {
        for to in all {
            count += 1;

            let id = database
                .insert_raw(&format!("k{count}"), "pending")
                .await
                .unwrap();

            for step in database_path(from) {
                database.set_status(id, step).await.unwrap();
            }

            let permitted = from == to
                || allowed
                    .iter()
                    .any(|(source, next)| *source == from && next.contains(&to));
            let result = database.set_status(id, to).await;

            assert_eq!(result.is_ok(), permitted, "{from} -> {to}");
        }
    }

    let id = database.insert_raw("money", "pending").await.unwrap();

    for statement in [
        "UPDATE payments SET amount_minor = amount_minor + 1 WHERE id = $1",
        "UPDATE payments SET currency = 'USD' WHERE id = $1",
        "UPDATE payments SET user_id = gen_random_uuid() WHERE id = $1",
        "DELETE FROM payments WHERE id = $1",
    ] {
        assert!(
            sqlx::query(statement)
                .bind(id)
                .execute(&database.pool)
                .await
                .is_err(),
            "`{statement}` must be rejected"
        );
    }

    sqlx::query("UPDATE payments SET reconcile_attempts = 1, updated_at = now() WHERE id = $1")
        .bind(id)
        .execute(&database.pool)
        .await
        .expect("a same-status bookkeeping update stays allowed");
}

fn database_path(status: &str) -> &'static [&'static str] {
    match status {
        "pending" => &[],
        "unknown" => &["unknown"],
        "approved" => &["approved"],
        "void_unknown" => &["approved", "void_unknown"],
        "declined" => &["declined"],
        "voided" => &["approved", "void_unknown", "voided"],
        other => panic!("no path to {other}"),
    }
}

#[tokio::test]
async fn the_state_machine_migration_reverts_and_applies_again_with_data() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let database = Database::start().await;
    let id = database.insert_raw("kept", "pending").await.unwrap();

    database.set_status(id, "approved").await.unwrap();
    sqlx::raw_sql(MACHINE_DOWN)
        .execute(&database.pool)
        .await
        .expect("down applies");

    database
        .insert_raw("loose", "approved")
        .await
        .expect("without the trigger an approved insert passes");
    database
        .set_status(id, "pending")
        .await
        .expect("without the machine the guard checks only identity and money");
    assert!(
        sqlx::query("UPDATE payments SET amount_minor = 5 WHERE id = $1")
            .bind(id)
            .execute(&database.pool)
            .await
            .is_err(),
        "the previous guard still protects the money"
    );
    sqlx::raw_sql(MACHINE_UP)
        .execute(&database.pool)
        .await
        .expect("up applies again over existing rows");

    assert!(database.insert_raw("again", "approved").await.is_err());
    assert!(database.set_status(id, "voided").await.is_err());
    database
        .set_status(id, "approved")
        .await
        .expect("pending to approved");
}

#[tokio::test]
async fn a_void_reaches_voided_only_through_void_unknown_and_the_migration_reverts() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let database = Database::start().await;
    let first = database.insert_raw("first", "pending").await.unwrap();
    let second = database.insert_raw("second", "pending").await.unwrap();

    database.set_status(first, "approved").await.unwrap();
    database.set_status(second, "approved").await.unwrap();

    assert!(
        database.set_status(first, "voided").await.is_err(),
        "an approved sale is not voided without a recorded void"
    );
    assert!(
        database
            .store
            .transition(database.tenant, first, &PaymentUpdate::voided())
            .await
            .unwrap()
            .is_none(),
        "the store refuses the jump as well"
    );

    sqlx::raw_sql(VOID_PATH_DOWN)
        .execute(&database.pool)
        .await
        .expect("down applies");
    database
        .set_status(first, "voided")
        .await
        .expect("the previous trigger allowed the jump");
    sqlx::raw_sql(VOID_PATH_UP)
        .execute(&database.pool)
        .await
        .expect("up applies again over existing rows");

    assert!(database.set_status(second, "voided").await.is_err());
    database
        .set_status(second, "void_unknown")
        .await
        .expect("approved to void_unknown");
    database
        .set_status(second, "voided")
        .await
        .expect("void_unknown to voided");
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
    assert_eq!(earlier, facepay_store::StuckPayments::default());
}

fn traced(
    db: &Database,
    key: &str,
    stan: u32,
) -> NewPayment {
    NewPayment {
        id: Uuid::new_v4(),
        tenant_id: db.tenant,
        terminal_id: db.terminal,
        user_id: db.user,
        idempotency_key: key.to_owned(),
        request_hash: "0".repeat(64),
        amount_minor: 1_000,
        currency: Currency::Uyu,
        merchant_reference: None,
        trace: Some(Trace {
            stan: Stan::new(stan).unwrap(),
            transmitted_at_unix: 1_700_000_000,
        }),
    }
}

#[tokio::test]
async fn a_trace_is_stored_with_the_pending_row_and_read_back() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let db = Database::start().await;
    let payment = traced(&db, "k-trace", 123_456);
    let Admission::Created(created) = db.store.admit(&payment).await.unwrap() else {
        panic!("the payment is new");
    };

    assert_eq!(created.trace, payment.trace);

    let read = db
        .store
        .payment(db.tenant, payment.id)
        .await
        .unwrap()
        .expect("stored");

    assert_eq!(read.trace, payment.trace);

    let untraced = db.admit("k-plain").await;
    let plain = db
        .store
        .payment(db.tenant, untraced)
        .await
        .unwrap()
        .unwrap();

    assert_eq!(plain.trace, None, "the JSON stand needs no trace");
}

#[tokio::test]
async fn the_trace_is_immutable_and_never_half_written() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let db = Database::start().await;
    let payment = traced(&db, "k-trace", 7);

    db.store.admit(&payment).await.unwrap();

    for statement in [
        "UPDATE payments SET stan = 8",
        "UPDATE payments SET transmitted_at = now()",
        "UPDATE payments SET stan = NULL, transmitted_at = NULL",
    ] {
        let refused = sqlx::query(statement).execute(&db.pool).await;

        assert!(refused.is_err(), "{statement} must be refused");
    }

    for statement in [
        "UPDATE payments SET stan = 0",
        "UPDATE payments SET stan = 1000000",
    ] {
        assert!(
            sqlx::query(statement).execute(&db.pool).await.is_err(),
            "{statement}"
        );
    }

    let half = sqlx::query(
        "INSERT INTO payments (tenant_id, terminal_id, user_id, idempotency_key, request_hash, \
                               amount_minor, currency, stan) \
         VALUES ($1, $2, $3, 'k-half', $4, 100, 'UYU', 9)",
    )
    .bind(db.tenant)
    .bind(db.terminal)
    .bind(db.user)
    .bind("0".repeat(64))
    .execute(&db.pool)
    .await;

    assert!(half.is_err(), "a trace number without its time is refused");
}

#[tokio::test]
async fn the_database_sequence_counts_from_one_and_wraps_after_the_last_number() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let db = Database::start().await;

    assert_eq!(db.store.next().await.unwrap().get(), 1);
    assert_eq!(db.store.next().await.unwrap().get(), 2);

    sqlx::query("SELECT setval('payment_stan_seq', 999998)")
        .execute(&db.pool)
        .await
        .unwrap();

    assert_eq!(db.store.next().await.unwrap().get(), 999_999);
    assert_eq!(db.store.next().await.unwrap().get(), 1, "never zero");
}

#[tokio::test]
async fn the_trace_migration_reverts_and_applies_again_without_losing_a_payment() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let db = Database::start().await;
    let kept = db.admit("k-kept").await;

    sqlx::raw_sql(TRACE_DOWN)
        .execute(&db.pool)
        .await
        .expect("down");

    let columns: i64 = sqlx::query(
        "SELECT count(*) AS n FROM information_schema.columns \
         WHERE table_name = 'payments' AND column_name IN ('stan', 'transmitted_at')",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap()
    .get("n");

    assert_eq!(columns, 0);

    sqlx::raw_sql(TRACE_UP)
        .execute(&db.pool)
        .await
        .expect("up again");

    let read = db.store.payment(db.tenant, kept).await.unwrap().unwrap();

    assert_eq!(read.trace, None);
}
