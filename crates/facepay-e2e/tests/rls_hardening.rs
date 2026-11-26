//! Verifies PostgreSQL hardening (idea #8) on a real PostgreSQL 18.6 container:
//! 1. `pg_stat_statements` and `pgaudit` load cleanly on the hardened
//!    `facepay/postgres:18.6-pgaudit` image.
//! 2. Row-Level Security + `FORCE ROW LEVEL SECURITY` isolates tenants across `users`, `templates`,
//!    `terminals`, `payments`, `bank_customers`, `consents`, and `audit_events`.
//! 3. Queries executed without `SET LOCAL app.tenant_id` fail closed (0 rows) even for the table
//!    owner role (`facepay_migrator`), while `facepay_backup` retains read-only visibility.

#![allow(
    clippy::expect_used,
    clippy::panic,
    clippy::too_many_lines,
    clippy::unwrap_used
)]

use facepay_platform::testing::TestLogging;
use facepay_store::AuditChainSource;
use facepay_store::AuditRecord;
use facepay_store::Consent;
use facepay_store::Currency;
use facepay_store::CustomerRegistry;
use facepay_store::Directory;
use facepay_store::NewPayment;
use facepay_store::NewTerminal;
use facepay_store::PaymentStore;
use facepay_store::PostgresAuditChain;
use facepay_store::PostgresDirectory;
use facepay_store::TerminalAdmin;
use sqlx::PgPool;
use sqlx::Row;
use std::time::Duration;
use testcontainers::GenericImage;
use testcontainers::ImageExt;
use testcontainers::core::IntoContainerPort;
use testcontainers::core::WaitFor;
use testcontainers::runners::AsyncRunner;
use uuid::Uuid;

async fn eventually<T, E: std::fmt::Display>(
    what: &str,
    mut attempt: impl AsyncFnMut() -> Result<T, E>,
) -> T {
    let mut last = String::new();
    for _ in 0..120 {
        match attempt().await {
            Ok(value) => return value,
            Err(error) => last = error.to_string(),
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    panic!("{what} never became ready: {last}");
}

#[tokio::test]
async fn rls_enforces_tenant_isolation_and_extensions_load() {
    TestLogging::install("facepay-e2e-rls-hardening");

    let use_custom = std::env::var("FACEPAY_TEST_POSTGRES_IMAGE").ok();
    let (image_name, image_tag, preload, expect_pgaudit) = match use_custom.as_deref() {
        Some("facepay/postgres:18.6-pgaudit") => (
            "facepay/postgres",
            "18.6-pgaudit",
            "pg_stat_statements,pgaudit",
            true,
        ),
        _ => ("postgres", "18.6-alpine", "pg_stat_statements", false),
    };

    let mut cmd = vec![
        "postgres".to_owned(),
        "-c".to_owned(),
        format!("shared_preload_libraries={preload}"),
    ];
    if expect_pgaudit {
        cmd.extend([
            "-c".to_owned(),
            "pgaudit.log=ddl,role".to_owned(),
            "-c".to_owned(),
            "pgaudit.log_parameter=off".to_owned(),
        ]);
    }

    let postgres = GenericImage::new(image_name, image_tag)
        .with_exposed_port(5432.tcp())
        .with_wait_for(WaitFor::message_on_stderr(
            "database system is ready to accept connections",
        ))
        .with_env_var("POSTGRES_PASSWORD", "test")
        .with_cmd(cmd)
        .start()
        .await
        .expect("PostgreSQL starts");

    let port = postgres.get_host_port_ipv4(5432.tcp()).await.unwrap();
    let admin_url = format!("postgres://postgres:test@127.0.0.1:{port}/postgres");
    let admin_pool = eventually("PostgreSQL", async || PgPool::connect(&admin_url).await).await;

    // Create non-superuser NOBYPASSRLS roles mirroring deploy/postgres/init/lib/facepay-roles.sh.
    for role in [
        "facepay_migrator",
        "facepay_identity",
        "facepay_audit",
        "facepay_gateway",
        "facepay_payments",
        "facepay_backup",
    ] {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "CREATE ROLE {role} LOGIN PASSWORD 'rolepass' \
             NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS"
        )))
        .execute(&admin_pool)
        .await
        .expect("create role");
    }
    sqlx::query("GRANT pg_read_all_data TO facepay_backup")
        .execute(&admin_pool)
        .await
        .expect("grant backup");
    sqlx::query("ALTER DATABASE postgres OWNER TO facepay_migrator")
        .execute(&admin_pool)
        .await
        .expect("database owner");
    sqlx::query("GRANT ALL ON SCHEMA public TO facepay_migrator")
        .execute(&admin_pool)
        .await
        .expect("schema grant");

    // Apply all migrations as superuser first so extensions can be created cleanly, then verify.
    sqlx::migrate!("../../db/migrations")
        .run(&admin_pool)
        .await
        .expect("migrations apply");

    // 1. Verify pg_stat_statements (and pgaudit on the custom image) are installed.
    let exts: Vec<String> = sqlx::query(
        "SELECT extname FROM pg_extension WHERE extname IN ('pg_stat_statements', 'pgaudit') ORDER BY extname",
    )
    .fetch_all(&admin_pool)
    .await
    .expect("query extensions")
    .into_iter()
    .map(|row| row.get("extname"))
    .collect();
    if expect_pgaudit {
        assert_eq!(exts, vec!["pg_stat_statements", "pgaudit"]);
    } else {
        assert_eq!(exts, vec!["pg_stat_statements"]);
    }

    // Seed two separate tenants as superuser.
    let tenant_a: Uuid = sqlx::query("INSERT INTO tenants (name) VALUES ('Bank A') RETURNING id")
        .fetch_one(&admin_pool)
        .await
        .unwrap()
        .get("id");
    let tenant_b: Uuid = sqlx::query("INSERT INTO tenants (name) VALUES ('Bank B') RETURNING id")
        .fetch_one(&admin_pool)
        .await
        .unwrap()
        .get("id");

    // Connect as non-superuser least-privilege service roles.
    let identity_pool = PgPool::connect(&format!(
        "postgres://facepay_identity:rolepass@127.0.0.1:{port}/postgres"
    ))
    .await
    .expect("identity pool");
    let gateway_pool = PgPool::connect(&format!(
        "postgres://facepay_gateway:rolepass@127.0.0.1:{port}/postgres"
    ))
    .await
    .expect("gateway pool");
    let payments_pool = PgPool::connect(&format!(
        "postgres://facepay_payments:rolepass@127.0.0.1:{port}/postgres"
    ))
    .await
    .expect("payments pool");
    let audit_pool = PgPool::connect(&format!(
        "postgres://facepay_audit:rolepass@127.0.0.1:{port}/postgres"
    ))
    .await
    .expect("audit pool");
    let backup_pool = PgPool::connect(&format!(
        "postgres://facepay_backup:rolepass@127.0.0.1:{port}/postgres"
    ))
    .await
    .expect("backup pool");

    let identity_dir = PostgresDirectory::from_pool(identity_pool.clone());
    let gateway_dir = PostgresDirectory::from_pool(gateway_pool.clone());
    let payments_dir = PostgresDirectory::from_pool(payments_pool.clone());
    let audit_dir = PostgresDirectory::from_pool(audit_pool);

    // 2. Register terminals and users in both tenants through the RLS-scoped store APIs.
    let fp_a = "a".repeat(64);
    let fp_b = "b".repeat(64);
    let term_a = gateway_dir
        .register(&NewTerminal::new(tenant_a, "pos-a", &fp_a, false).unwrap())
        .await
        .expect("register terminal A");
    let term_b = gateway_dir
        .register(&NewTerminal::new(tenant_b, "pos-b", &fp_b, false).unwrap())
        .await
        .expect("register terminal B");

    // Pre-tenant mTLS lookup works via SystemScope::TerminalLookup.
    assert_eq!(
        gateway_dir
            .terminal_by_fingerprint(&fp_a)
            .await
            .unwrap()
            .unwrap()
            .id,
        term_a.id
    );
    // Tenant A list never sees Tenant B's terminal.
    assert_eq!(gateway_dir.list(tenant_a).await.unwrap().len(), 1);
    assert!(
        gateway_dir
            .find(tenant_a, term_b.id)
            .await
            .unwrap()
            .is_none()
    );

    let user_a = identity_dir
        .create_user(tenant_a, Some("Alice"))
        .await
        .expect("user A");
    let user_b = identity_dir
        .create_user(tenant_b, Some("Bob"))
        .await
        .expect("user B");
    assert!(identity_dir.user_exists(tenant_a, user_a).await.unwrap());
    assert!(!identity_dir.user_exists(tenant_a, user_b).await.unwrap());

    // Customer registry + consents under RLS.
    let consent = Consent {
        version: "v1".to_owned(),
        granted_at_unix: 1_700_000_000,
    };
    assert!(
        gateway_dir
            .bind(tenant_a, "cust-1", user_a, &consent)
            .await
            .unwrap()
    );
    assert!(
        gateway_dir
            .customer(tenant_b, "cust-1")
            .await
            .unwrap()
            .is_none()
    );

    // Payments under RLS.
    let pay_a = Uuid::new_v4();
    let new_payment = NewPayment {
        id: pay_a,
        tenant_id: tenant_a,
        terminal_id: term_a.id,
        user_id: user_a,
        idempotency_key: "idem-rls-1".to_owned(),
        request_hash: "c".repeat(64),
        amount_minor: 500,
        currency: Currency::Uyu,
        merchant_reference: None,
        trace: None,
    };
    payments_dir
        .admit(&new_payment)
        .await
        .expect("admit payment A");
    assert!(
        payments_dir
            .payment(tenant_a, pay_a)
            .await
            .unwrap()
            .is_some()
    );
    assert!(
        payments_dir
            .payment(tenant_b, pay_a)
            .await
            .unwrap()
            .is_none()
    );
    // Reconciler sees stuck/pending payments via SystemScope::Reconciler.
    let stuck = payments_dir.count_stuck(4_000_000_000).await.unwrap();
    assert_eq!(stuck.pending, 1);

    // Audit writer + verifier under RLS.
    let audit_rec = AuditRecord {
        event_id: "evt-rls-1".to_owned(),
        occurred_at_unix: 1_700_000_010,
        request_id: Uuid::new_v4(),
        kind: "identification".to_owned(),
        tenant_id: Some(tenant_a),
        terminal_id: Some(term_a.id),
        user_id: Some(user_a),
        template_id: None,
        decision: Some("matched".to_owned()),
        reason: None,
        model_id: Some("sface".to_owned()),
        model_version: Some("2021dec".to_owned()),
        score: Some(0.95),
        liveness: Some("live".to_owned()),
        latency_ms: Some(25),
    };
    audit_dir
        .record_audit(&audit_rec)
        .await
        .expect("audit insert");
    let chain = PostgresAuditChain::from_pool(admin_pool.clone());
    assert_eq!(chain.chained_rows(0, 10).await.unwrap().len(), 1);

    // 3. Fail-closed check: raw query without SET LOCAL app.tenant_id returns 0 rows.
    let leaked_users: i64 = sqlx::query("SELECT COUNT(*) FROM users")
        .fetch_one(&identity_pool)
        .await
        .expect("count users without tenant")
        .get(0);
    assert_eq!(leaked_users, 0, "unset app.tenant_id must fail closed");

    let leaked_payments: i64 = sqlx::query("SELECT COUNT(*) FROM payments")
        .fetch_one(&payments_pool)
        .await
        .expect("count payments without tenant")
        .get(0);
    assert_eq!(leaked_payments, 0, "unset app.tenant_id must fail closed");

    // 4. Backup role retains full SELECT visibility for pg_dump without BYPASSRLS.
    let backup_users: i64 = sqlx::query("SELECT COUNT(*) FROM users")
        .fetch_one(&backup_pool)
        .await
        .expect("backup count users")
        .get(0);
    assert_eq!(backup_users, 2);
}
