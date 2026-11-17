//! The same customer journey on real NATS (JetStream), PostgreSQL and Qdrant in Docker.
//! Needs a running Docker daemon.

// Test code: panicking is how a failure is reported.
#![allow(
    clippy::expect_used,
    clippy::panic,
    clippy::too_many_lines,
    clippy::unwrap_used
)]

use facepay_e2e::ENROLLING_TERMINAL;
use facepay_e2e::Parts;
use facepay_e2e::REGULAR_TERMINAL;
use facepay_e2e::Stack;
use facepay_e2e::scenarios;
use facepay_messaging::KvNonceStore;
use facepay_messaging::KvOutboxStore;
use facepay_messaging::NatsTransport;
use facepay_platform::ShutdownSignal;
use facepay_platform::testing::TestLogging;
use facepay_proto::facepay::common::v1::LivenessVerdict;
use facepay_store::PostgresDirectory;
use facepay_store::QdrantIndex;
use sqlx::PgPool;
use sqlx::Row;
use std::sync::Arc;
use std::time::Duration;
use testcontainers::GenericImage;
use testcontainers::ImageExt;
use testcontainers::core::IntoContainerPort;
use testcontainers::core::WaitFor;
use testcontainers::runners::AsyncRunner;
use uuid::Uuid;

/// Retries `attempt` for up to a minute: containers report ready a little before they are.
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

async fn audit_kinds(pool: &PgPool) -> Vec<String> {
    sqlx::query("SELECT kind::text AS kind FROM audit_events")
        .fetch_all(pool)
        .await
        .expect("audit rows are readable")
        .into_iter()
        .map(|row| row.get::<String, _>("kind"))
        .collect()
}

#[tokio::test]
async fn the_customer_journey_works_on_real_infrastructure() {
    TestLogging::install("facepay-e2e-infrastructure");

    let nats = GenericImage::new("nats", "2.15.2-alpine")
        .with_exposed_port(4222.tcp())
        .with_wait_for(WaitFor::message_on_stderr("Server is ready"))
        .with_cmd(["--jetstream"])
        .start()
        .await
        .expect("NATS starts");
    let postgres = GenericImage::new("postgres", "18.6-alpine")
        .with_exposed_port(5432.tcp())
        .with_wait_for(WaitFor::message_on_stderr(
            "database system is ready to accept connections",
        ))
        .with_env_var("POSTGRES_PASSWORD", "test")
        .start()
        .await
        .expect("PostgreSQL starts");
    let qdrant = GenericImage::new("qdrant/qdrant", "v1.20.0")
        .with_exposed_port(6334.tcp())
        .with_wait_for(WaitFor::message_on_stdout("Qdrant gRPC listening on 6334"))
        .start()
        .await
        .expect("Qdrant starts");

    let database = format!(
        "postgres://postgres:test@127.0.0.1:{}/postgres",
        postgres.get_host_port_ipv4(5432.tcp()).await.unwrap()
    );
    let pool = eventually("PostgreSQL", async || PgPool::connect(&database).await).await;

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

    for (name, fingerprint, can_enroll) in [
        ("till", REGULAR_TERMINAL, false),
        ("desk", ENROLLING_TERMINAL, true),
    ] {
        sqlx::query("INSERT INTO terminals (tenant_id, name, certificate_fingerprint, can_enroll) VALUES ($1, $2, $3, $4)")
            .bind(tenant)
            .bind(name)
            .bind(fingerprint)
            .bind(can_enroll)
            .execute(&pool)
            .await
            .expect("terminal is registered");
    }

    let nats_url = format!(
        "127.0.0.1:{}",
        nats.get_host_port_ipv4(4222.tcp()).await.unwrap()
    );
    let client = eventually("NATS", async || facepay_messaging::connect(&nats_url).await).await;
    let transport = Arc::new(NatsTransport::new(client.clone()));

    transport
        .ensure_audit_stream()
        .await
        .expect("the audit stream exists");

    let qdrant_url = format!(
        "http://127.0.0.1:{}",
        qdrant.get_host_port_ipv4(6334.tcp()).await.unwrap()
    );
    let directory = Arc::new(PostgresDirectory::from_pool(pool.clone()));
    let serving = Arc::clone(&transport);
    let stack = eventually("Qdrant", async || {
        let index = QdrantIndex::connect(&qdrant_url)?;

        facepay_store::VectorIndex::ensure_collection(&index, "readiness_probe", 4).await?;

        Ok::<_, facepay_store::StoreError>(Arc::new(index))
    })
    .await;

    let stack = Stack::assemble(
        Parts {
            directory: directory.clone(),
            index: stack,
            nonces: Arc::new(
                KvNonceStore::open(client.clone(), Duration::from_secs(120))
                    .await
                    .expect("nonce bucket"),
            ),
            audit_outbox: Arc::new(
                KvOutboxStore::open(client.clone(), 1)
                    .await
                    .expect("audit outbox bucket"),
            ),
            transport: transport.clone(),
            rate_limit: 1_000,
            liveness: LivenessVerdict::Live,
            require_enrollment_consent: false,
        },
        Stack::identity_config(Stack::dimension()),
        async move |subject, handler| {
            serving
                .serve(subject.name(), handler)
                .await
                .expect("the subject is served");
        },
    )
    .await;

    let (stop, signal) = ShutdownSignal::manual();
    let auditor = tokio::spawn(audit_service::run(
        client.clone(),
        directory.clone(),
        signal,
    ));
    let expected = scenarios::journey(&stack).await;
    let mut kinds = Vec::new();

    for _ in 0..40 {
        kinds = audit_kinds(&pool).await;

        if expected
            .iter()
            .all(|kind| kinds.iter().any(|seen| seen == kind))
        {
            break;
        }

        tokio::time::sleep(Duration::from_millis(500)).await;
    }

    for kind in &expected {
        assert!(
            kinds.iter().any(|seen| seen == kind),
            "no {kind} row in {kinds:?}"
        );
    }

    let templates: i64 = sqlx::query("SELECT count(*) AS n FROM templates WHERE status = 'active'")
        .fetch_one(&pool)
        .await
        .unwrap()
        .get("n");

    assert_eq!(templates, 0, "erasure revoked every template");

    let erased: i64 = sqlx::query(
        "SELECT count(*) AS n FROM users WHERE status = 'erased' AND display_name IS NULL",
    )
    .fetch_one(&pool)
    .await
    .unwrap()
    .get("n");

    assert_eq!(
        erased, 2,
        "both erased users (the journey's and the one enrolled with a context image) keep their          row but lose their name"
    );
    assert!(
        sqlx::query("UPDATE audit_events SET reason = 'tampered'")
            .execute(&pool)
            .await
            .is_err(),
        "the audit trail is append-only"
    );

    stop.fire();
    auditor
        .await
        .expect("the audit consumer ends")
        .expect("without an error");
}
