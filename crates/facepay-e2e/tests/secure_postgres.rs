//! The per-service PostgreSQL roles of the secure profile: the init script that creates them,
//! the migration that grants them, and the real store code running under each role. Needs a
//! running Docker daemon.

// Test code: panicking is how a failure is reported.
#![allow(
    clippy::expect_used,
    clippy::panic,
    clippy::too_many_lines,
    clippy::unwrap_used
)]

use facepay_platform::testing::TestLogging;
use facepay_store::Admission;
use facepay_store::AuditRecord;
use facepay_store::Consent;
use facepay_store::Currency;
use facepay_store::CustomerRegistry;
use facepay_store::Directory;
use facepay_store::NewPayment;
use facepay_store::NewTemplate;
use facepay_store::NewTerminal;
use facepay_store::PaymentStatus;
use facepay_store::PaymentStore;
use facepay_store::PaymentUpdate;
use facepay_store::PostgresDirectory;
use facepay_store::StatusChange;
use facepay_store::TerminalAdmin;
use facepay_store::TerminalAdminError;
use facepay_store::TerminalStatus;
use facepay_store::Trace;
use facepay_store::TraceAllocator;
use sqlx::PgPool;
use sqlx::Row;
use std::time::Duration;
use testcontainers::ContainerAsync;
use testcontainers::CopyTargetOptions;
use testcontainers::GenericImage;
use testcontainers::ImageExt;
use testcontainers::core::IntoContainerPort;
use testcontainers::core::WaitFor;
use testcontainers::runners::AsyncRunner;
use uuid::Uuid;

const INIT_SCRIPT: &str = include_str!("../../../deploy/postgres/init/10-facepay-roles.sh");
// The init script is an entry point; the work is in the library it sources.
const INIT_LIBRARY: &str = include_str!("../../../deploy/postgres/init/lib/facepay-roles.sh");

const DATABASE: &str = "facepay";

const SERVICE_ROLES: [&str; 4] = [
    "facepay_identity",
    "facepay_audit",
    "facepay_gateway",
    "facepay_payments",
];

const LAST_OLD_MIGRATION: i64 = 20_261_108_120_100;

const BEFORE: i64 = 20_261_109_130_000;

const TERMINAL_FINGERPRINT: &str =
    "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

fn password(role: &str) -> String {
    format!("test-password-{role}")
}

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

fn denied<T>(result: Result<T, sqlx::Error>) -> bool {
    let Err(sqlx::Error::Database(error)) = result else {
        return false;
    };

    error.code().as_deref() == Some("42501")
}

struct Server {
    _container: ContainerAsync<GenericImage>,
    port: u16,
}

impl Server {
    async fn start(with_roles: bool) -> Self {
        let mut image = GenericImage::new("postgres", "18.6-alpine")
            .with_exposed_port(5432.tcp())
            .with_wait_for(WaitFor::message_on_stderr(
                "database system is ready to accept connections",
            ))
            .with_env_var("POSTGRES_PASSWORD", "test")
            .with_env_var("POSTGRES_DB", DATABASE)
            .with_startup_timeout(Duration::from_secs(300));

        if with_roles {
            image = image
                .with_copy_to(
                    CopyTargetOptions::new("/docker-entrypoint-initdb.d/10-facepay-roles.sh")
                        .with_mode(0o755),
                    INIT_SCRIPT.as_bytes().to_vec(),
                )
                .with_copy_to(
                    CopyTargetOptions::new("/docker-entrypoint-initdb.d/lib/facepay-roles.sh")
                        .with_mode(0o644),
                    INIT_LIBRARY.as_bytes().to_vec(),
                )
                .with_env_var("FACEPAY_DB_MIGRATOR_PASSWORD", password("facepay_migrator"));

            for (variable, role) in [
                ("FACEPAY_DB_IDENTITY_PASSWORD", "facepay_identity"),
                ("FACEPAY_DB_AUDIT_PASSWORD", "facepay_audit"),
                ("FACEPAY_DB_GATEWAY_PASSWORD", "facepay_gateway"),
                ("FACEPAY_DB_PAYMENTS_PASSWORD", "facepay_payments"),
                ("FACEPAY_DB_BACKUP_PASSWORD", "facepay_backup"),
            ] {
                image = image.with_env_var(variable, password(role));
            }
        }

        let container = image.start().await.expect("PostgreSQL starts");
        let port = container.get_host_port_ipv4(5432.tcp()).await.unwrap();

        Self {
            _container: container,
            port,
        }
    }

    async fn pool(
        &self,
        user: &str,
        password: &str,
    ) -> PgPool {
        let url = format!(
            "postgres://{user}:{password}@127.0.0.1:{}/{DATABASE}",
            self.port
        );

        eventually(user, async || {
            PgPool::connect(&url)
                .await
                .map_err(|error| error.to_string())
        })
        .await
    }
}

async fn seed(pool: &PgPool) -> (Uuid, Uuid) {
    let tenant: Uuid = sqlx::query("INSERT INTO tenants (name) VALUES ('Demo') RETURNING id")
        .fetch_one(pool)
        .await
        .unwrap()
        .get("id");
    let terminal: Uuid = sqlx::query(
        "INSERT INTO terminals (tenant_id, name, certificate_fingerprint, can_enroll) \
         VALUES ($1, 'till', $2, true) RETURNING id",
    )
    .bind(tenant)
    .bind(TERMINAL_FINGERPRINT)
    .fetch_one(pool)
    .await
    .unwrap()
    .get("id");

    (tenant, terminal)
}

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
        facepay_store::AuditWrite::Duplicate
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
            "INSERT INTO payments (tenant_id, terminal_id, user_id, idempotency_key,              request_hash, amount_minor, currency, status)              VALUES ($1, $2, $3, 'forged', $4, 1, 'UYU', 'approved')",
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
    assert!(
        sqlx::query("UPDATE payments SET status = 'pending' WHERE id = $1")
            .bind(sale.id)
            .execute(&payments_pool)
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
            denied(sqlx::query("INSERT INTO audit_events (occurred_at, request_id, kind, event_id) VALUES (now(), gen_random_uuid(), 'access_denied', 'x')")
                .execute(pool)
                .await),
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
    assert!(
        sqlx::query("UPDATE audit_events SET reason = 'tampered'")
            .execute(&migrator)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM payments")
            .execute(&migrator)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn the_grants_apply_to_an_existing_database_and_revert_cleanly() {
    TestLogging::install("facepay-e2e-secure-postgres");

    let server = Server::start(false).await;
    let pool = server.pool("postgres", "test").await;
    let migrations = sqlx::migrate!("../../db/migrations");

    migrations
        .run_to(LAST_OLD_MIGRATION, &pool)
        .await
        .expect("the earlier migrations apply");

    let (tenant, _terminal) = seed(&pool).await;

    // No service role exists yet: the new migration still applies and grants nothing.
    migrations
        .run(&pool)
        .await
        .expect("the roles migration applies on a database that has data");

    for role in SERVICE_ROLES {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "CREATE ROLE {role} LOGIN PASSWORD 'unused'"
        )))
        .execute(&pool)
        .await
        .unwrap();
    }

    let privileges = async |role: &str, table: &str, privilege: &str| -> bool {
        sqlx::query("SELECT has_table_privilege($1, $2, $3) AS granted")
            .bind(role)
            .bind(table)
            .bind(privilege)
            .fetch_one(&pool)
            .await
            .unwrap()
            .get("granted")
    };

    assert!(!privileges("facepay_audit", "audit_events", "INSERT").await);

    // Roles created after the migration receive the grants when the function is called.
    sqlx::query("SELECT facepay_grant_service_roles()")
        .execute(&pool)
        .await
        .unwrap();

    assert!(privileges("facepay_audit", "audit_events", "INSERT").await);
    assert!(!privileges("facepay_audit", "audit_events", "SELECT").await);
    assert!(!privileges("facepay_audit", "audit_events", "UPDATE").await);
    assert!(!privileges("facepay_audit", "audit_events", "DELETE").await);
    assert!(privileges("facepay_payments", "payments", "INSERT").await);
    assert!(!privileges("facepay_payments", "payments", "DELETE").await);
    assert!(privileges("facepay_identity", "users", "INSERT").await);
    assert!(!privileges("facepay_identity", "users", "DELETE").await);
    assert!(privileges("facepay_gateway", "bank_customers", "DELETE").await);
    assert!(!privileges("facepay_gateway", "templates", "SELECT").await);

    // Calling it again changes nothing and fails nothing.
    sqlx::query("SELECT facepay_grant_service_roles()")
        .execute(&pool)
        .await
        .unwrap();

    migrations
        .undo(&pool, LAST_OLD_MIGRATION)
        .await
        .expect("the roles migration reverts");

    let remaining: i64 = sqlx::query(
        "SELECT count(*) AS n FROM information_schema.role_table_grants \
         WHERE grantee = ANY($1)",
    )
    .bind(SERVICE_ROLES.map(str::to_owned).to_vec())
    .fetch_one(&pool)
    .await
    .unwrap()
    .get("n");

    assert_eq!(remaining, 0, "the revert took every table privilege back");
    assert!(
        sqlx::query("SELECT facepay_grant_service_roles()")
            .execute(&pool)
            .await
            .is_err(),
        "the grant function is gone"
    );

    let tenants: i64 = sqlx::query("SELECT count(*) AS n FROM tenants WHERE id = $1")
        .bind(tenant)
        .fetch_one(&pool)
        .await
        .unwrap()
        .get("n");

    assert_eq!(tenants, 1, "the revert left the data alone");

    migrations
        .run(&pool)
        .await
        .expect("the migration applies again after a revert");
    assert!(privileges("facepay_audit", "audit_events", "INSERT").await);
}

#[tokio::test]
async fn the_audit_integrity_migration_applies_on_data_reverts_and_applies_again() {
    TestLogging::install("facepay-e2e-secure-postgres");

    let server = Server::start(false).await;
    let pool = server.pool("postgres", "test").await;
    let migrations = sqlx::migrate!("../../db/migrations");

    migrations
        .run_to(BEFORE, &pool)
        .await
        .expect("the earlier migrations apply");

    let (tenant, terminal) = seed(&pool).await;

    for _ in 0..3 {
        sqlx::query(
            "INSERT INTO audit_events (occurred_at, request_id, kind, tenant_id, terminal_id)              VALUES (now(), gen_random_uuid(), 'access_denied', $1, $2)",
        )
        .bind(tenant)
        .bind(terminal)
        .execute(&pool)
        .await
        .unwrap();
    }

    migrations
        .run(&pool)
        .await
        .expect("the migration applies on a database that has audit rows");

    let head = sqlx::query("SELECT legacy_rows, seq FROM audit_chain_head")
        .fetch_one(&pool)
        .await
        .unwrap();

    assert_eq!(head.get::<i64, _>("legacy_rows"), 3);
    assert_eq!(head.get::<i64, _>("seq"), 0);

    sqlx::query(
        "INSERT INTO audit_events (occurred_at, request_id, kind, event_id)          VALUES (now(), gen_random_uuid(), 'access_denied', 'one')",
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(
        sqlx::query(
            "INSERT INTO audit_events (occurred_at, request_id, kind)              VALUES (now(), gen_random_uuid(), 'access_denied')",
        )
        .execute(&pool)
        .await
        .is_err(),
        "a new row needs an event id"
    );

    migrations
        .undo(&pool, BEFORE)
        .await
        .expect("the migration reverts");

    let rows: i64 = sqlx::query("SELECT count(*) AS n FROM audit_events")
        .fetch_one(&pool)
        .await
        .unwrap()
        .get("n");

    assert_eq!(rows, 4, "the revert kept every audit row");

    migrations
        .run(&pool)
        .await
        .expect("the migration applies again after a revert");

    let head = sqlx::query("SELECT legacy_rows, seq FROM audit_chain_head")
        .fetch_one(&pool)
        .await
        .unwrap();

    assert_eq!(head.get::<i64, _>("legacy_rows"), 4);
}

#[tokio::test]
async fn terminal_administration_runs_under_the_gateway_role_and_the_guards_hold() {
    TestLogging::install("facepay-e2e-secure-postgres");

    let server = Server::start(true).await;
    let migrator = server
        .pool("facepay_migrator", &password("facepay_migrator"))
        .await;

    sqlx::migrate!("../../db/migrations")
        .run(&migrator)
        .await
        .expect("the owner role applies every migration");

    let (tenant, seeded) = seed(&migrator).await;
    let other_tenant: Uuid =
        sqlx::query("INSERT INTO tenants (name) VALUES ('Other') RETURNING id")
            .fetch_one(&migrator)
            .await
            .unwrap()
            .get("id");
    let gateway_pool = server
        .pool("facepay_gateway", &password("facepay_gateway"))
        .await;
    let gateway = PostgresDirectory::from_pool(gateway_pool.clone());
    let fingerprint = "b".repeat(64);
    let new = NewTerminal::new(tenant, "till 2", &fingerprint, true).unwrap();

    let registered = gateway.register(&new).await.unwrap();

    assert_eq!(registered.status, TerminalStatus::Active);
    assert!(registered.can_enroll);
    assert_eq!(registered.certificate_fingerprint, fingerprint);
    assert!(registered.created_at_unix > 0);
    assert!(matches!(
        gateway.register(&new).await,
        Err(TerminalAdminError::DuplicateFingerprint)
    ));
    assert!(matches!(
        gateway
            .register(&NewTerminal::new(Uuid::new_v4(), "x", &"c".repeat(64), false).unwrap())
            .await,
        Err(TerminalAdminError::UnknownTenant)
    ));
    assert_eq!(gateway.list(tenant).await.unwrap().len(), 2);
    assert_eq!(gateway.list(other_tenant).await.unwrap().len(), 0);
    assert!(
        gateway
            .find(other_tenant, registered.id)
            .await
            .unwrap()
            .is_none(),
        "another tenant cannot see the terminal"
    );
    assert!(matches!(
        gateway
            .change_status(other_tenant, registered.id, StatusChange::Block)
            .await,
        Err(TerminalAdminError::NotFound)
    ));
    assert!(
        gateway
            .terminal_by_fingerprint(&fingerprint)
            .await
            .unwrap()
            .is_some()
    );

    let blocked = gateway
        .change_status(tenant, registered.id, StatusChange::Block)
        .await
        .unwrap();

    assert_eq!(blocked.status, TerminalStatus::Suspended);
    assert!(
        gateway
            .terminal_by_fingerprint(&fingerprint)
            .await
            .unwrap()
            .is_none(),
        "a blocked terminal is not found by the very next lookup"
    );
    assert!(matches!(
        gateway
            .change_status(tenant, registered.id, StatusChange::Block)
            .await,
        Err(TerminalAdminError::InvalidTransition { .. })
    ));

    gateway
        .change_status(tenant, registered.id, StatusChange::Unblock)
        .await
        .unwrap();

    assert!(
        gateway
            .terminal_by_fingerprint(&fingerprint)
            .await
            .unwrap()
            .is_some()
    );

    let revoked = gateway
        .change_status(tenant, registered.id, StatusChange::Revoke)
        .await
        .unwrap();

    assert_eq!(revoked.status, TerminalStatus::Revoked);
    assert!(
        gateway
            .terminal_by_fingerprint(&fingerprint)
            .await
            .unwrap()
            .is_none()
    );

    for change in [
        StatusChange::Unblock,
        StatusChange::Block,
        StatusChange::Revoke,
    ] {
        assert!(
            matches!(
                gateway.change_status(tenant, registered.id, change).await,
                Err(TerminalAdminError::InvalidTransition {
                    from: "revoked",
                    ..
                })
            ),
            "a revoked terminal accepts no change"
        );
    }

    // The gateway role holds exactly the columns the admin API needs.
    for statement in [
        "UPDATE terminals SET name = 'renamed'",
        "UPDATE terminals SET can_enroll = NOT can_enroll",
        "UPDATE terminals SET tenant_id = tenant_id",
        "UPDATE terminals SET certificate_fingerprint = certificate_fingerprint",
        "UPDATE terminals SET last_seen_at = now()",
        "DELETE FROM terminals",
        "SELECT last_seen_at FROM terminals",
    ] {
        assert!(
            denied(sqlx::query(statement).execute(&gateway_pool).await),
            "the gateway role must not run: {statement}"
        );
    }

    assert!(denied(
        sqlx::query(
            "INSERT INTO terminals (tenant_id, name, certificate_fingerprint, status) \
             VALUES ($1, 'sneaky', $2, 'revoked')"
        )
        .bind(tenant)
        .bind("d".repeat(64))
        .execute(&gateway_pool)
        .await
    ));

    // The other service roles gain nothing on terminals.
    for (user, role) in [
        ("facepay_identity", "identity"),
        ("facepay_audit", "audit"),
        ("facepay_payments", "payments"),
    ] {
        let pool = server.pool(user, &password(user)).await;

        for statement in [
            "UPDATE terminals SET status = 'suspended'",
            "DELETE FROM terminals",
        ] {
            assert!(
                denied(sqlx::query(statement).execute(&pool).await),
                "{role} must not run: {statement}"
            );
        }

        assert!(
            denied(
                sqlx::query(
                    "INSERT INTO terminals (tenant_id, name, certificate_fingerprint) \
                     VALUES ($1, 'x', $2)"
                )
                .bind(tenant)
                .bind("e".repeat(64))
                .execute(&pool)
                .await
            ),
            "{role} must not insert terminals"
        );
    }

    // The triggers bind the table owner as well.
    let refusal = async |statement: &'static str, id: Uuid| -> String {
        sqlx::query(statement)
            .bind(id)
            .execute(&migrator)
            .await
            .expect_err("the trigger refuses")
            .to_string()
    };

    assert!(
        refusal(
            "UPDATE terminals SET status = 'active' WHERE id = $1",
            registered.id
        )
        .await
        .contains("revoked terminal can never be changed")
    );
    assert!(
        refusal(
            "UPDATE terminals SET name = 'again' WHERE id = $1",
            registered.id
        )
        .await
        .contains("revoked terminal can never be changed")
    );
    assert!(
        refusal("DELETE FROM terminals WHERE id = $1", seeded)
            .await
            .contains("never deleted")
    );
    assert!(
        refusal(
            "UPDATE terminals SET tenant_id = (SELECT id FROM tenants WHERE name = 'Other') WHERE id = $1",
            seeded
        )
        .await
        .contains("identity of a terminal is immutable")
    );
    assert!(
        refusal(
            "UPDATE terminals SET certificate_fingerprint = repeat('f', 64) WHERE id = $1",
            seeded
        )
        .await
        .contains("identity of a terminal is immutable")
    );
}
