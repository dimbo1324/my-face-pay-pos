use super::Server;
use super::TERMINAL_FINGERPRINT;
use super::denied;
use super::password;
use super::seed;
use super::tenant_connection;
use facepay_platform::testing::TestLogging;
use facepay_store::Admission;
use facepay_store::AuditRecord;
use facepay_store::AuditWrite;
use facepay_store::Consent;
use facepay_store::Currency;
use facepay_store::CustomerRegistry;
use facepay_store::Directory;
use facepay_store::NewPayment;
use facepay_store::NewTemplate;
use facepay_store::PaymentStatus;
use facepay_store::PaymentStore;
use facepay_store::PaymentUpdate;
use facepay_store::PostgresDirectory;
use facepay_store::Trace;
use facepay_store::TraceAllocator;
use uuid::Uuid;

#[tokio::test]
async fn each_role_can_run_its_service_queries_and_nothing_more() {
    TestLogging::install("facepay-e2e-secure-postgres");

    let server = Server::start(true).await;
    let migrator = server
        .pool("facepay_migrator", &password("facepay_migrator"))
        .await;

    sqlx::migrate!("../../db/migrations")
        .run(&migrator)
        .await
        .expect("the owner role applies every migration");

    let profiling: Option<String> = sqlx::query_scalar(
        "SELECT extname::text FROM pg_extension WHERE extname = 'pg_stat_statements'",
    )
    .fetch_optional(&migrator)
    .await
    .expect("the extensions are listed");
    assert_eq!(
        profiling.as_deref(),
        Some("pg_stat_statements"),
        "the superuser bootstrap installs query profiling"
    );

    let (tenant, terminal) = seed(&migrator).await;
    let identity_pool = server
        .pool("facepay_identity", &password("facepay_identity"))
        .await;
    let audit_pool = server
        .pool("facepay_audit", &password("facepay_audit"))
        .await;
    let gateway_pool = server
        .pool("facepay_gateway", &password("facepay_gateway"))
        .await;
    let payments_pool = server
        .pool("facepay_payments", &password("facepay_payments"))
        .await;

    // identity-service: users, templates, tenants.
    let identity = PostgresDirectory::from_pool(identity_pool.clone());
    let user = identity.create_user(tenant, Some("Ana")).await.unwrap();
    let by_terminal = identity
        .create_user_for_terminal(tenant, terminal, None)
        .await
        .unwrap();
    let template = NewTemplate {
        id: Uuid::new_v4(),
        user_id: user,
        tenant_id: tenant,
        model_id: "sface".to_owned(),
        model_version: "1".to_owned(),
        dimension: 128,
        collection: "faces_sface_1".to_owned(),
        quality_score: Some(0.9),
    };

    identity.create_template(&template).await.unwrap();

    assert!(identity.tenant(tenant).await.unwrap().is_some());
    assert_eq!(
        identity
            .display_name(tenant, user)
            .await
            .unwrap()
            .as_deref(),
        Some("Ana")
    );
    assert!(identity.user_exists(tenant, user).await.unwrap());
    assert_eq!(
        identity
            .active_templates(tenant, &[template.id])
            .await
            .unwrap(),
        vec![template.id]
    );
    assert_eq!(
        identity
            .revoke_user_templates(tenant, user)
            .await
            .unwrap()
            .len(),
        1
    );

    identity
        .mark_vectors_removed(tenant, &[template.id])
        .await
        .unwrap();
    identity.erase_user(tenant, user).await.unwrap();

    // audit-service: appends, and nothing else.
    let audit = PostgresDirectory::from_pool(audit_pool.clone());

    audit
        .record_audit(&AuditRecord {
            event_id: "0b6b2f0e-6a5c-4f0e-9d1c-1c1d3b6f9a10:identification".to_owned(),
            request_id: Uuid::new_v4(),
            kind: "identification".to_owned(),
            tenant_id: Some(tenant),
            terminal_id: Some(terminal),
            user_id: Some(by_terminal),
            decision: Some("matched".to_owned()),
            liveness: Some("live".to_owned()),
            occurred_at_unix: 1_790_000_000,
            ..AuditRecord::default()
        })
        .await
        .unwrap();

    // The same event id again: ON CONFLICT DO NOTHING needs nothing beyond INSERT.
    assert_eq!(
        audit
            .record_audit(&AuditRecord {
                event_id: "0b6b2f0e-6a5c-4f0e-9d1c-1c1d3b6f9a10:identification".to_owned(),
                request_id: Uuid::new_v4(),
                kind: "identification".to_owned(),
                occurred_at_unix: 1_790_000_000,
                ..AuditRecord::default()
            })
            .await
            .unwrap(),
        AuditWrite::Duplicate
    );

    // gateway: terminals, users, the bank-channel link tables.
    let gateway = PostgresDirectory::from_pool(gateway_pool.clone());
    let found = gateway
        .terminal_by_fingerprint(TERMINAL_FINGERPRINT)
        .await
        .unwrap()
        .expect("the terminal is found");

    assert_eq!(found.id, terminal);
    assert!(gateway.user_exists(tenant, by_terminal).await.unwrap());
    assert!(
        gateway
            .user_created_by_terminal(tenant, by_terminal, terminal)
            .await
            .unwrap()
    );

    let customer_user = identity.create_user(tenant, None).await.unwrap();
    let consent = Consent {
        version: "2026-11".to_owned(),
        granted_at_unix: 1_790_000_000,
    };

    assert!(
        gateway
            .bind(tenant, "customer-1", customer_user, &consent)
            .await
            .unwrap()
    );
    assert!(
        gateway
            .customer(tenant, "customer-1")
            .await
            .unwrap()
            .is_some()
    );
    assert!(gateway.unbind(tenant, "customer-1").await.unwrap());

    // payment-adapter: payments only.
    let payments = PostgresDirectory::from_pool(payments_pool.clone());
    let sale = NewPayment {
        id: Uuid::new_v4(),
        tenant_id: tenant,
        terminal_id: terminal,
        user_id: by_terminal,
        idempotency_key: "sale-1".to_owned(),
        request_hash: "b".repeat(64),
        amount_minor: 1_500,
        currency: Currency::Uyu,
        merchant_reference: None,
        trace: None,
    };

    assert!(matches!(
        payments.admit(&sale).await.unwrap(),
        Admission::Created(_)
    ));

    let approved = payments
        .transition(tenant, sale.id, &PaymentUpdate::approved(None))
        .await
        .unwrap()
        .expect("a pending payment can be approved");

    assert_eq!(approved.status, PaymentStatus::Approved);
    assert!(payments.payment(tenant, sale.id).await.unwrap().is_some());

    // The payment role draws trace numbers from the shared sequence, writes the trace with the
    // pending row, and cannot change it afterwards.
    let number = payments
        .next()
        .await
        .expect("the payment role may draw a number");
    let traced = NewPayment {
        id: Uuid::new_v4(),
        idempotency_key: "sale-traced".to_owned(),
        trace: Some(Trace {
            stan: number,
            transmitted_at_unix: 1_790_000_000,
        }),
        ..sale.clone()
    };

    assert!(matches!(
        payments.admit(&traced).await.unwrap(),
        Admission::Created(_)
    ));
    assert!(
        denied(
            sqlx::query("UPDATE payments SET stan = 1 WHERE id = $1")
                .bind(traced.id)
                .execute(&payments_pool)
                .await
        ),
        "the role has no UPDATE grant on the trace"
    );
    assert!(
        denied(
            sqlx::query("SELECT nextval('payment_stan_seq')")
                .execute(&identity_pool)
                .await
        ),
        "no other role may draw trace numbers"
    );

    // The state machine holds for the payment role too: it may insert any column, yet the
    // trigger refuses a row that starts anywhere but `pending` and any illegal transition.
    assert!(
        sqlx::query(
            "INSERT INTO payments (tenant_id, terminal_id, user_id, idempotency_key, \
             request_hash, amount_minor, currency, status) \
             VALUES ($1, $2, $3, 'forged', $4, 1, 'UYU', 'approved')",
        )
        .bind(tenant)
        .bind(terminal)
        .bind(by_terminal)
        .bind("c".repeat(64))
        .execute(&payments_pool)
        .await
        .is_err(),
        "a payment cannot be inserted as approved"
    );
    let mut payments_in_tenant = tenant_connection(&payments_pool, tenant).await;
    assert!(
        sqlx::query("UPDATE payments SET status = 'pending' WHERE id = $1")
            .bind(sale.id)
            .execute(&mut payments_in_tenant)
            .await
            .is_err(),
        "an approved payment cannot go back to pending"
    );
    assert!(
        payments
            .transition(tenant, sale.id, &PaymentUpdate::void_unknown())
            .await
            .unwrap()
            .is_some()
    );

    // What each role must NOT be able to do. Every refusal is a privilege error (42501), so it
    // is the grant that stops the statement, not a trigger or a constraint behind it.
    assert!(denied(
        sqlx::query("SELECT 1 FROM audit_events")
            .execute(&audit_pool)
            .await
    ));
    assert!(denied(
        sqlx::query("SELECT 1 FROM audit_chain_head")
            .execute(&audit_pool)
            .await
    ));
    assert!(denied(
        sqlx::query("UPDATE audit_chain_head SET seq = seq + 1")
            .execute(&audit_pool)
            .await
    ));
    assert!(denied(
        sqlx::query("UPDATE audit_events SET reason = 'x'")
            .execute(&audit_pool)
            .await
    ));
    assert!(denied(
        sqlx::query("DELETE FROM audit_events")
            .execute(&audit_pool)
            .await
    ));
    assert!(denied(
        sqlx::query("SELECT 1 FROM users")
            .execute(&audit_pool)
            .await
    ));
    assert!(denied(
        sqlx::query("SELECT 1 FROM payments")
            .execute(&audit_pool)
            .await
    ));

    for (name, pool) in [
        ("identity", &identity_pool),
        ("gateway", &gateway_pool),
        ("payments", &payments_pool),
    ] {
        assert!(
            denied(
                sqlx::query(
                    "INSERT INTO audit_events (occurred_at, request_id, kind, event_id) \
                     VALUES (now(), gen_random_uuid(), 'access_denied', 'x')"
                )
                .execute(pool)
                .await
            ),
            "{name} can write the audit trail"
        );
        assert!(
            denied(
                sqlx::query("SELECT 1 FROM audit_events")
                    .execute(pool)
                    .await
            ),
            "{name} can read the audit trail"
        );
    }

    assert!(denied(
        sqlx::query("DELETE FROM users")
            .execute(&identity_pool)
            .await
    ));
    assert!(denied(
        sqlx::query("DELETE FROM templates")
            .execute(&identity_pool)
            .await
    ));
    assert!(denied(
        sqlx::query("UPDATE templates SET dimension = 64")
            .execute(&identity_pool)
            .await
    ));
    assert!(denied(
        sqlx::query("SELECT 1 FROM terminals")
            .execute(&identity_pool)
            .await
    ));
    assert!(denied(
        sqlx::query("SELECT 1 FROM payments")
            .execute(&identity_pool)
            .await
    ));
    assert!(denied(
        sqlx::query("SELECT 1 FROM bank_customers")
            .execute(&identity_pool)
            .await
    ));

    assert!(denied(
        sqlx::query("SELECT display_name FROM users")
            .execute(&gateway_pool)
            .await
    ));
    assert!(denied(
        sqlx::query("SELECT last_seen_at FROM terminals")
            .execute(&gateway_pool)
            .await
    ));
    assert!(denied(
        sqlx::query("UPDATE terminals SET can_enroll = true")
            .execute(&gateway_pool)
            .await
    ));
    assert!(denied(
        sqlx::query("INSERT INTO users (tenant_id) VALUES ($1)")
            .bind(tenant)
            .execute(&gateway_pool)
            .await
    ));
    assert!(denied(
        sqlx::query("SELECT 1 FROM payments")
            .execute(&gateway_pool)
            .await
    ));
    assert!(denied(
        sqlx::query("SELECT 1 FROM templates")
            .execute(&gateway_pool)
            .await
    ));

    assert!(denied(
        sqlx::query("DELETE FROM payments")
            .execute(&payments_pool)
            .await
    ));
    assert!(denied(
        sqlx::query("UPDATE payments SET amount_minor = 1")
            .execute(&payments_pool)
            .await
    ));
    assert!(denied(
        sqlx::query("UPDATE payments SET user_id = user_id")
            .execute(&payments_pool)
            .await
    ));
    assert!(denied(
        sqlx::query("SELECT 1 FROM users")
            .execute(&payments_pool)
            .await
    ));
    assert!(denied(
        sqlx::query("SELECT 1 FROM terminals")
            .execute(&payments_pool)
            .await
    ));

    for (name, pool) in [
        ("identity", &identity_pool),
        ("audit", &audit_pool),
        ("gateway", &gateway_pool),
        ("payments", &payments_pool),
    ] {
        assert!(
            denied(
                sqlx::query("CREATE TABLE intruder (i int)")
                    .execute(pool)
                    .await
            ),
            "{name} can create tables"
        );
        assert!(
            denied(sqlx::query("TRUNCATE users").execute(pool).await),
            "{name} can truncate"
        );
        assert!(
            denied(
                sqlx::query("SELECT facepay_grant_service_roles()")
                    .execute(pool)
                    .await
            ),
            "{name} can re-grant privileges"
        );
    }

    // The triggers behind the grants are untouched: even the owner cannot rewrite history.
    let mut owner = tenant_connection(&migrator, tenant).await;
    // Row-level security has no UPDATE policy on audit_events, so the owner does not even
    // reach a row; the append-only trigger stands behind it.
    let tampering = sqlx::query("UPDATE audit_events SET reason = 'tampered'")
        .execute(&mut owner)
        .await;
    assert!(
        tampering
            .as_ref()
            .map_or(true, |result| result.rows_affected() == 0),
        "the owner rewrote audit history: {tampering:?}"
    );
    assert!(
        sqlx::query("DELETE FROM payments")
            .execute(&mut owner)
            .await
            .is_err()
    );
}
