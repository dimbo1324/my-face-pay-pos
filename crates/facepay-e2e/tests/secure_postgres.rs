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

#[path = "secure_postgres/service_roles.rs"]
mod service_roles;
#[path = "secure_postgres/terminal_admin.rs"]
mod terminal_admin;

use facepay_platform::testing::TestLogging;
use sqlx::PgConnection;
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
                ("FACEPAY_DB_MONITOR_PASSWORD", "facepay_monitor"),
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

/// A connection outside the pool whose session runs in `tenant`'s row-level-security scope, so
/// a raw statement reaches the rows (and the triggers behind them) instead of matching nothing.
async fn tenant_connection(
    pool: &PgPool,
    tenant: Uuid,
) -> PgConnection {
    let mut connection = pool.acquire().await.unwrap().detach();
    sqlx::query("SELECT set_config('app.tenant_id', $1, false)")
        .bind(tenant.to_string())
        .execute(&mut connection)
        .await
        .unwrap();

    connection
}

async fn seed(pool: &PgPool) -> (Uuid, Uuid) {
    let tenant: Uuid = sqlx::query("INSERT INTO tenants (name) VALUES ('Demo') RETURNING id")
        .fetch_one(pool)
        .await
        .unwrap()
        .get("id");
    // Row-level security is forced on terminals, owner included: the row is written in its
    // tenant's scope, as every service write is.
    let mut transaction = pool.begin().await.unwrap();
    sqlx::query("SELECT set_config('app.tenant_id', $1, true)")
        .bind(tenant.to_string())
        .execute(&mut *transaction)
        .await
        .unwrap();
    let terminal: Uuid = sqlx::query(
        "INSERT INTO terminals (tenant_id, name, certificate_fingerprint, can_enroll) \
         VALUES ($1, 'till', $2, true) RETURNING id",
    )
    .bind(tenant)
    .bind(TERMINAL_FINGERPRINT)
    .fetch_one(&mut *transaction)
    .await
    .unwrap()
    .get("id");
    transaction.commit().await.unwrap();

    (tenant, terminal)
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
            "INSERT INTO audit_events (occurred_at, request_id, kind, tenant_id, terminal_id) \
             VALUES (now(), gen_random_uuid(), 'access_denied', $1, $2)",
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
        "INSERT INTO audit_events (occurred_at, request_id, kind, event_id) \
         VALUES (now(), gen_random_uuid(), 'access_denied', 'one')",
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(
        sqlx::query(
            "INSERT INTO audit_events (occurred_at, request_id, kind) \
             VALUES (now(), gen_random_uuid(), 'access_denied')",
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
async fn the_monitoring_role_reads_statistics_and_no_table_data() {
    TestLogging::install("facepay-e2e-secure-postgres");

    let server = Server::start(true).await;
    let migrator = server
        .pool("facepay_migrator", &password("facepay_migrator"))
        .await;

    sqlx::migrate!("../../db/migrations")
        .run(&migrator)
        .await
        .expect("the owner role applies every migration");

    let monitor = server
        .pool("facepay_monitor", &password("facepay_monitor"))
        .await;

    let sessions: i64 = sqlx::query_scalar("SELECT count(*) FROM pg_stat_activity")
        .fetch_one(&monitor)
        .await
        .expect("the exporter's role reads the activity view");
    let databases: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_stat_database WHERE datname = current_database()",
    )
    .fetch_one(&monitor)
    .await
    .expect("the exporter's role reads the database statistics");

    assert!(sessions >= 1);
    assert_eq!(databases, 1);

    for table in [
        "terminals",
        "users",
        "templates",
        "payments",
        "audit_events",
    ] {
        let readable: bool = sqlx::query_scalar("SELECT has_table_privilege($1, $2, 'SELECT')")
            .bind("facepay_monitor")
            .bind(table)
            .fetch_one(&monitor)
            .await
            .unwrap();

        assert!(!readable, "facepay_monitor must not read {table}");
    }

    assert!(
        sqlx::query("SELECT count(*) FROM terminals")
            .fetch_one(&monitor)
            .await
            .is_err(),
        "a table read is refused"
    );
}
