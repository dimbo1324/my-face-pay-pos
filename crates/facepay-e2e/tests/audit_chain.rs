//! Audit deduplication and the tamper-evidence hash chain on a real PostgreSQL (and NATS for
//! the redelivery path) in Docker: the trigger and the Rust verifier must agree, tampering
//! must be found, concurrent writers must keep one chain. Needs a running Docker daemon.

// Test code: panicking is how a failure is reported.
#![allow(
    clippy::expect_used,
    clippy::panic,
    clippy::too_many_lines,
    clippy::unwrap_used
)]

use audit_service::chain::BreakKind;
use audit_service::chain::ChainBreak;
use audit_service::chain::ChainExporter;
use audit_service::chain::ChainVerifier;
use audit_service::chain::SegmentDirectory;
use audit_service::chain::Verdict;
use facepay_messaging::Bus;
use facepay_messaging::KvOutboxStore;
use facepay_messaging::NatsTransport;
use facepay_messaging::Transport;
use facepay_platform::ShutdownSignal;
use facepay_platform::testing::TestLogging;
use facepay_proto::Subject;
use facepay_proto::facepay::audit::v1::AuditEvent;
use facepay_proto::facepay::audit::v1::EventKind;
use facepay_proto::facepay::common::v1::Envelope;
use facepay_store::AuditRecord;
use facepay_store::AuditWrite;
use facepay_store::Directory;
use facepay_store::PostgresAuditChain;
use facepay_store::PostgresDirectory;
use gateway::AuditOutbox;
use gateway::AuditOutboxPolicy;
use prost::Message;
use sqlx::PgPool;
use sqlx::Row;
use std::sync::Arc;
use std::time::Duration;
use testcontainers::ContainerAsync;
use testcontainers::GenericImage;
use testcontainers::ImageExt;
use testcontainers::core::IntoContainerPort;
use testcontainers::core::WaitFor;
use testcontainers::runners::AsyncRunner;
use uuid::Uuid;

const LOG: &str = "facepay-e2e-audit-chain";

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

/// One PostgreSQL container; each scenario gets a database of its own.
struct Server {
    _container: ContainerAsync<GenericImage>,
    port: u16,
}

/// A migrated database with one tenant and terminal, reached as the superuser.
struct Database {
    pool: PgPool,
    tenant: Uuid,
    terminal: Uuid,
}

impl Server {
    async fn start() -> Self {
        let container = GenericImage::new("postgres", "18.6-alpine")
            .with_exposed_port(5432.tcp())
            .with_wait_for(WaitFor::message_on_stderr(
                "database system is ready to accept connections",
            ))
            .with_env_var("POSTGRES_PASSWORD", "test")
            .with_startup_timeout(Duration::from_secs(300))
            .start()
            .await
            .expect("PostgreSQL starts");
        let port = container.get_host_port_ipv4(5432.tcp()).await.unwrap();

        Self {
            _container: container,
            port,
        }
    }

    async fn database(
        &self,
        name: &str,
    ) -> Database {
        let admin = self.pool("postgres").await;

        sqlx::query(sqlx::AssertSqlSafe(format!("CREATE DATABASE {name}")))
            .execute(&admin)
            .await
            .unwrap();

        let pool = self.pool(name).await;

        sqlx::migrate!("../../db/migrations")
            .run(&pool)
            .await
            .expect("migrations apply");

        let tenant: Uuid = sqlx::query("INSERT INTO tenants (name) VALUES ('Demo') RETURNING id")
            .fetch_one(&pool)
            .await
            .unwrap()
            .get("id");
        let terminal: Uuid = sqlx::query(
            "INSERT INTO terminals (tenant_id, name, certificate_fingerprint) \
             VALUES ($1, 'till', $2) RETURNING id",
        )
        .bind(tenant)
        .bind("b".repeat(64))
        .fetch_one(&pool)
        .await
        .unwrap()
        .get("id");

        Database {
            pool,
            tenant,
            terminal,
        }
    }

    async fn pool(
        &self,
        database: &str,
    ) -> PgPool {
        let url = format!(
            "postgres://postgres:test@127.0.0.1:{}/{database}",
            self.port
        );

        eventually("PostgreSQL", async || PgPool::connect(&url).await).await
    }
}

impl Database {
    fn record(
        &self,
        event_id: &str,
    ) -> AuditRecord {
        AuditRecord {
            event_id: event_id.to_owned(),
            request_id: Uuid::new_v4(),
            kind: "identification".to_owned(),
            tenant_id: Some(self.tenant),
            terminal_id: Some(self.terminal),
            decision: Some("matched".to_owned()),
            reason: Some("MATCH".to_owned()),
            model_id: Some("sface".to_owned()),
            model_version: Some("2021dec".to_owned()),
            score: Some(0.912_345_7),
            liveness: Some("live".to_owned()),
            latency_ms: Some(87),
            occurred_at_unix: 1_790_000_000,
            ..AuditRecord::default()
        }
    }

    async fn store(
        &self,
        count: usize,
    ) {
        let directory = PostgresDirectory::from_pool(self.pool.clone());

        for index in 0..count {
            let mut record = self.record(&format!("{}:identification", Uuid::new_v4()));

            if index % 3 == 1 {
                "access_denied".clone_into(&mut record.kind);
                record.decision = None;
                record.score = None;
                record.model_id = None;
                record.model_version = None;
                record.liveness = None;
                record.reason = Some("REQUEST_REPLAYED".to_owned());
            }

            assert_eq!(
                directory.record_audit(&record).await.unwrap(),
                AuditWrite::Stored
            );
        }
    }

    async fn verdict(&self) -> Verdict {
        ChainVerifier::new(&PostgresAuditChain::from_pool(self.pool.clone()))
            .verify(None)
            .await
            .unwrap()
    }

    async fn tamper(
        &self,
        statement: &str,
    ) {
        let mut connection = self.pool.acquire().await.unwrap();

        sqlx::query("ALTER TABLE audit_events DISABLE TRIGGER USER")
            .execute(&mut *connection)
            .await
            .unwrap();
        sqlx::query(sqlx::AssertSqlSafe(statement.to_owned()))
            .execute(&mut *connection)
            .await
            .unwrap();
        sqlx::query("ALTER TABLE audit_events ENABLE TRIGGER USER")
            .execute(&mut *connection)
            .await
            .unwrap();
    }

    async fn id_at(
        &self,
        seq: i64,
    ) -> Uuid {
        sqlx::query("SELECT id FROM audit_events WHERE chain_seq = $1")
            .bind(seq)
            .fetch_one(&self.pool)
            .await
            .unwrap()
            .get("id")
    }
}

fn broken(verdict: Verdict) -> ChainBreak {
    match verdict {
        Verdict::Broken(broken) => broken,
        Verdict::Intact(summary) => panic!("the chain verified: {summary:?}"),
    }
}

#[tokio::test]
async fn the_database_chain_verifies_and_every_kind_of_tampering_is_found() {
    TestLogging::install(LOG);

    let server = Server::start().await;

    // A clean database: the trigger's hashes are the ones the Rust verifier computes.
    let clean = server.database("clean").await;

    assert!(matches!(clean.verdict().await, Verdict::Intact(_)));

    clean.store(12).await;

    let Verdict::Intact(summary) = clean.verdict().await else {
        panic!("a chain written by the trigger verifies");
    };

    assert_eq!((summary.legacy_rows, summary.chained_rows), (0, 12));

    let head: i64 = sqlx::query("SELECT seq FROM audit_chain_head")
        .fetch_one(&clean.pool)
        .await
        .unwrap()
        .get("seq");

    assert_eq!(head, 12);

    // The owner cannot move the head backwards, delete it or truncate either table.
    for statement in [
        "UPDATE audit_chain_head SET seq = seq - 1",
        "UPDATE audit_chain_head SET seq = seq + 2",
        "UPDATE audit_chain_head SET row_hash = row_hash",
        "DELETE FROM audit_chain_head",
        "TRUNCATE audit_chain_head",
        "TRUNCATE audit_events",
        "UPDATE audit_events SET row_hash = prev_hash",
        "DELETE FROM audit_events WHERE chain_seq = 1",
    ] {
        assert!(
            sqlx::query(statement).execute(&clean.pool).await.is_err(),
            "{statement} was accepted"
        );
    }

    // A modified row.
    let modified = server.database("modified").await;

    modified.store(6).await;
    modified
        .tamper("UPDATE audit_events SET reason = 'tampered' WHERE chain_seq = 4")
        .await;

    let found = broken(modified.verdict().await);

    assert_eq!(found.kind, BreakKind::RowHash);
    assert_eq!(found.seq, Some(4));
    assert_eq!(found.row_id, Some(modified.id_at(4).await));
    assert!(found.recorded_at.unwrap().ends_with('Z'));

    // A deleted row.
    let deleted = server.database("deleted").await;

    deleted.store(6).await;
    deleted
        .tamper("DELETE FROM audit_events WHERE chain_seq = 3")
        .await;

    let found = broken(deleted.verdict().await);

    assert_eq!(found.kind, BreakKind::Gap { expected_seq: 3 });
    assert_eq!(found.row_id, Some(deleted.id_at(4).await));

    // A reordered insert: two rows exchange their positions.
    let reordered = server.database("reordered").await;

    reordered.store(6).await;
    // The position is unique and checked row by row, so the exchange goes through free
    // positions: both rows leave, then arrive at each other's place.
    reordered
        .tamper("UPDATE audit_events SET chain_seq = chain_seq + 1000000 WHERE chain_seq IN (2, 5)")
        .await;
    reordered
        .tamper(
            "UPDATE audit_events SET chain_seq = CASE chain_seq WHEN 1000002 THEN 5 ELSE 2 END \
             WHERE chain_seq IN (1000002, 1000005)",
        )
        .await;

    let found = broken(reordered.verdict().await);

    assert_eq!(found.seq, Some(2));
    assert_eq!(found.kind, BreakKind::PreviousHash);

    // A row slipped in with the chain trigger off carries no chain position.
    let slipped = server.database("slipped").await;

    slipped.store(3).await;

    // The table refuses such a row even with the triggers off (`audit_events_chained`); an
    // owner who drops that constraint as well is the case the verifier still has to catch.
    let refused = {
        let mut connection = slipped.pool.acquire().await.unwrap();

        sqlx::query("ALTER TABLE audit_events DISABLE TRIGGER USER")
            .execute(&mut *connection)
            .await
            .unwrap();

        let outcome = sqlx::query(
            "INSERT INTO audit_events (occurred_at, request_id, kind, event_id)              VALUES (now(), gen_random_uuid(), 'access_denied', 'forged')",
        )
        .execute(&mut *connection)
        .await;

        sqlx::query("ALTER TABLE audit_events ENABLE TRIGGER USER")
            .execute(&mut *connection)
            .await
            .unwrap();

        outcome
    };

    assert!(refused.is_err(), "the chain check refuses an unchained row");

    slipped
        .tamper("ALTER TABLE audit_events DROP CONSTRAINT audit_events_chained")
        .await;
    slipped
        .tamper(
            "INSERT INTO audit_events (occurred_at, request_id, kind, event_id) \
             VALUES (now(), gen_random_uuid(), 'access_denied', 'forged')",
        )
        .await;

    assert!(matches!(
        broken(slipped.verdict().await).kind,
        BreakKind::LegacyAnchor { .. }
    ));
}

#[tokio::test]
async fn an_event_id_is_stored_once_and_two_writers_keep_one_chain() {
    TestLogging::install(LOG);

    let server = Server::start().await;
    let database = server.database("concurrent").await;
    let first = Arc::new(PostgresDirectory::from_pool(
        server.pool("concurrent").await,
    ));
    let second = Arc::new(PostgresDirectory::from_pool(
        server.pool("concurrent").await,
    ));
    let repeated = database.record("0b6b2f0e-6a5c-4f0e-9d1c-1c1d3b6f9a10:enrollment");

    assert_eq!(
        first.record_audit(&repeated).await.unwrap(),
        AuditWrite::Stored
    );
    assert_eq!(
        second.record_audit(&repeated).await.unwrap(),
        AuditWrite::Duplicate
    );

    // Two audit-service instances write 200 distinct events and 50 shared ones at once.
    let shared: Vec<AuditRecord> = (0..50)
        .map(|_| database.record(&format!("{}:payment:settled", Uuid::new_v4())))
        .collect();
    let mut tasks = Vec::new();

    for writer in [&first, &second] {
        for index in 0..100 {
            let writer = Arc::clone(writer);
            let record = database.record(&format!("{}:identification", Uuid::new_v4()));
            let shared = shared[index % 50].clone();

            tasks.push(tokio::spawn(async move {
                writer.record_audit(&record).await.unwrap();
                writer.record_audit(&shared).await.unwrap()
            }));
        }
    }

    let mut stored_shared = 0;

    for task in tasks {
        if task.await.unwrap() == AuditWrite::Stored {
            stored_shared += 1;
        }
    }

    assert_eq!(
        stored_shared, 50,
        "each shared event is stored by one writer only"
    );

    let rows: i64 = sqlx::query("SELECT count(*) AS n FROM audit_events")
        .fetch_one(&database.pool)
        .await
        .unwrap()
        .get("n");

    assert_eq!(rows, 1 + 200 + 50);

    let Verdict::Intact(summary) = database.verdict().await else {
        panic!("concurrent writers keep one valid chain");
    };

    assert_eq!(summary.chained_rows, 251);

    // An export of this chain is incremental and idempotent on the real database too.
    let directory = tempfile_directory();
    let segments = SegmentDirectory::new(directory.path());
    let source = PostgresAuditChain::from_pool(database.pool.clone());
    let clock: audit_service::chain::MicrosClock = Arc::new(|| 1_800_000_000_000_000);
    let exported = ChainExporter::new(&source, segments.clone(), 100, clock.clone())
        .export()
        .await
        .unwrap();

    assert_eq!((exported.rows, exported.segments.len()), (251, 3));

    database.store(5).await;

    let next = ChainExporter::new(&source, segments.clone(), 100, clock.clone())
        .export()
        .await
        .unwrap();
    let again = ChainExporter::new(&source, segments.clone(), 100, clock)
        .export()
        .await
        .unwrap();

    assert_eq!((next.rows, next.position), (5, 256));
    assert_eq!((again.rows, again.position), (0, 256));
    assert!(matches!(
        ChainVerifier::new(&source)
            .verify(Some(&segments))
            .await
            .unwrap(),
        Verdict::Intact(_)
    ));
}

fn tempfile_directory() -> TempDirectory {
    TempDirectory::new()
}

/// A directory under `out/` removed when the test ends.
struct TempDirectory {
    path: std::path::PathBuf,
}

impl TempDirectory {
    fn new() -> Self {
        let root = std::env::var_os("FACEPAY_OUT_DIR")
            .map_or_else(|| std::path::PathBuf::from("out"), std::path::PathBuf::from);
        let path = root
            .join("test-results")
            .join("audit-chain")
            .join(Uuid::new_v4().to_string());

        std::fs::create_dir_all(&path).unwrap();

        Self { path }
    }

    fn path(&self) -> &std::path::Path {
        &self.path
    }
}

impl Drop for TempDirectory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn audit_event(event_id: &str) -> AuditEvent {
    AuditEvent {
        envelope: Some(Envelope::new(
            "2c5ea4c0-4067-4f6b-9ad0-1b2d0f1f6c11",
            "gateway",
        )),
        kind: EventKind::Payment as i32,
        occurred_at: Some(facepay_proto::Timestamp {
            seconds: 1_800_000_000,
            nanos: 0,
        }),
        reason: "SALE_APPROVED".to_owned(),
        event_id: event_id.to_owned(),
        ..AuditEvent::default()
    }
}

#[tokio::test]
async fn an_outbox_retry_after_the_duplicate_window_is_not_stored_twice() {
    TestLogging::install(LOG);

    let nats = GenericImage::new("nats", "2.15.2-alpine")
        .with_exposed_port(4222.tcp())
        .with_wait_for(WaitFor::message_on_stderr("Server is ready"))
        .with_cmd(["--jetstream"])
        .start()
        .await
        .expect("NATS starts");
    let server = Server::start().await;
    let database = server.database("redelivery").await;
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

    let event_id = "0b6b2f0e-6a5c-4f0e-9d1c-1c1d3b6f9a10:payment:settled";
    let outbox = AuditOutbox::new(
        Arc::new(
            KvOutboxStore::open(client.clone(), 1)
                .await
                .expect("the bucket is created"),
        ),
        Bus::new(transport.clone()),
        Arc::new(|| 1_800_000_060),
        AuditOutboxPolicy::default(),
    );
    let (stop, signal) = ShutdownSignal::manual();

    // The event goes through the outbox once...
    outbox
        .stash(event_id, &audit_event(event_id))
        .await
        .unwrap();
    assert_eq!(outbox.drain_once(&signal).await.delivered, 1);

    // ...and again after the stream's duplicate window has passed, which the stream can only
    // see as a new message id. An old producer's event without an id is sent twice as well.
    transport
        .publish_acked(
            Subject::AUDIT_EVENT.name(),
            "after-the-window",
            audit_event(event_id).encode_to_vec().into(),
        )
        .await
        .unwrap();

    // The same bytes twice: the envelope carries a fresh message id on every construction, so
    // the old producer's repeat has to be one encoded event published under two stream ids.
    let legacy = audit_event("").encode_to_vec();

    for message_id in ["legacy-1", "legacy-2"] {
        transport
            .publish_acked(
                Subject::AUDIT_EVENT.name(),
                message_id,
                legacy.clone().into(),
            )
            .await
            .unwrap();
    }

    let auditor = tokio::spawn(audit_service::run(
        client.clone(),
        Arc::new(PostgresDirectory::from_pool(database.pool.clone())),
        signal,
    ));
    let count = async |id: &str| -> i64 {
        sqlx::query("SELECT count(*) AS n FROM audit_events WHERE event_id = $1 OR ($1 = '' AND event_id LIKE 'sha256:%')")
            .bind(id)
            .fetch_one(&database.pool)
            .await
            .unwrap()
            .get("n")
    };
    let mut consumed = false;

    for _ in 0..60 {
        let pending = async_nats::jetstream::new(client.clone())
            .get_stream("AUDIT")
            .await
            .unwrap()
            .get_consumer::<async_nats::jetstream::consumer::pull::Config>("audit-writer")
            .await;

        if let Ok(mut consumer) = pending
            && let Ok(info) = consumer.info().await
            && info.num_pending == 0
            && info.num_ack_pending == 0
            && info.delivered.stream_sequence >= 4
        {
            consumed = true;

            break;
        }

        tokio::time::sleep(Duration::from_millis(500)).await;
    }

    assert!(consumed, "audit-service consumed all four messages");
    assert_eq!(count(event_id).await, 1, "the retried event is stored once");
    assert_eq!(
        count("").await,
        1,
        "the old producer's repeat is stored once"
    );
    assert!(matches!(database.verdict().await, Verdict::Intact(_)));

    stop.fire();
    auditor
        .await
        .expect("the audit consumer ends")
        .expect("without an error");
}

#[tokio::test]
async fn the_function_hardening_migration_reverts_and_reapplies_with_the_chain_intact() {
    TestLogging::install(LOG);

    let server = Server::start().await;
    let database = server.database("hardening").await;
    let migrator = sqlx::migrate!("../../db/migrations");
    let hardening = 20_261_109_160_000_i64;
    let before = hardening - 1;

    database.store(4).await;

    let public_grants = |name: &'static str| {
        let pool = database.pool.clone();

        async move {
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "SELECT has_function_privilege('public', '{name}'::regprocedure, 'EXECUTE') AS granted"
            )))
            .fetch_one(&pool)
            .await
            .unwrap()
            .get::<bool, _>("granted")
        }
    };

    assert!(!public_grants("audit_chain_field(bytea)").await);
    assert!(!public_grants("audit_events_chain()").await);
    assert!(matches!(database.verdict().await, Verdict::Intact(_)));

    migrator.undo(&database.pool, before).await.expect("down");

    assert!(public_grants("audit_chain_field(bytea)").await);

    database.store(3).await;

    assert!(matches!(database.verdict().await, Verdict::Intact(_)));

    migrator.run(&database.pool).await.expect("up again");
    database.store(3).await;

    let Verdict::Intact(summary) = database.verdict().await else {
        panic!("rows written before and after the hardening share one chain");
    };

    assert_eq!(summary.chained_rows, 10);
    assert!(!public_grants("audit_chain_row_hash(bytea, audit_events)").await);
}
