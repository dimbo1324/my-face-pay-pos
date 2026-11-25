use super::Database;
use super::MACHINE_DOWN;
use super::MACHINE_UP;
use super::TRACE_DOWN;
use super::TRACE_UP;
use super::VOID_PATH_DOWN;
use super::VOID_PATH_UP;
use facepay_platform::testing::TestLogging;
use facepay_store::Admission;
use facepay_store::Currency;
use facepay_store::NewPayment;
use facepay_store::PaymentStore;
use facepay_store::PaymentUpdate;
use facepay_store::Stan;
use facepay_store::Trace;
use facepay_store::TraceAllocator;
use sqlx::Row;
use uuid::Uuid;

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
            "INSERT INTO payments (id, tenant_id, terminal_id, user_id, idempotency_key, \
             request_hash, amount_minor, currency) VALUES ($1, $2, $3, $4, $5, $6, 1000, $7)",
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
