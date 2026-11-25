//! The payment store on a real PostgreSQL in Docker: the reconciliation migration, the
//! atomic claim and the immutability trigger. Needs a running Docker daemon.

// Test code: panicking is how a failure is reported.
#![allow(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

#[path = "postgres_payments/reconciliation.rs"]
mod reconciliation;
#[path = "postgres_payments/schema_and_trace.rs"]
mod schema_and_trace;

use facepay_store::Admission;
use facepay_store::Currency;
use facepay_store::NewPayment;
use facepay_store::PaymentStore;
use facepay_store::PostgresDirectory;
use facepay_store::ReconcileWindow;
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
