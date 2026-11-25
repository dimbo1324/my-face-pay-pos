//! Writes every audit event from the JetStream stream `AUDIT` into the append-only
//! `audit_events` table, once per event id. Events carry no biometric data by construction.
//! The table's hash chain is checked and exported by the `audit-chain` tool ([`chain`]).

pub mod chain;
pub mod launch;

mod metrics;
mod persist;

use async_nats::jetstream;
use async_nats::jetstream::AckKind;
use async_nats::jetstream::consumer::pull;
use facepay_messaging::MessagingError;
use facepay_platform::ShutdownSignal;
use facepay_platform::hex_lower;
use facepay_proto::JetStreamStream;
use facepay_proto::facepay::audit::v1::AuditEvent;
use facepay_proto::facepay::audit::v1::EventKind;
use facepay_proto::facepay::common::v1::Decision;
use facepay_proto::facepay::common::v1::LivenessVerdict;
use facepay_store::AuditRecord;
use facepay_store::Directory;
use futures::StreamExt;
pub use metrics::AuditMetrics;
use persist::Persisted;
use persist::persist;
use prost::Message;
use sha2::Digest;
use sha2::Sha256;
use std::sync::Arc;
use std::time::Duration;
use std::time::Instant;
use uuid::Uuid;

pub const SERVICE: &str = "audit-service";

const CONSUMER: &str = "audit-writer";

const DERIVED_EVENT_ID_PREFIX: &str = "sha256:";

const CONSUMER_ACK_WAIT: Duration = Duration::from_secs(30);

const MAX_RETRY_DOUBLINGS: u32 = 6;

const MAX_RETRY_DELAY: Duration = Duration::from_mins(1);

/// Everything the service needs from its environment (`FACEPAY_AUDIT_SERVICE__*`).
#[derive(Debug, serde::Deserialize)]
pub struct ServiceConfig {
    pub nats_url: String,
    pub database_url: facepay_platform::Secret,
    /// Demand TLS on every link; without it the optional blocks below decide.
    #[serde(default)]
    pub require_tls: bool,
    /// CA and client certificate for NATS (`FACEPAY_AUDIT_SERVICE__TLS__*`).
    #[serde(default)]
    pub tls: Option<facepay_platform::TlsClientConfig>,
    #[serde(default)]
    pub nats_auth: Option<facepay_messaging::NatsAuth>,
    /// CA and client certificate for PostgreSQL (`...__DATABASE_TLS__*`).
    #[serde(default)]
    pub database_tls: Option<facepay_platform::TlsClientConfig>,
    /// Replicas of the audit stream: 1 on a single server, 3 on a three-node cluster.
    #[serde(default = "default_stream_replicas")]
    pub audit_stream_replicas: usize,
}

const fn default_stream_replicas() -> usize {
    1
}

/// Connects NATS and PostgreSQL and writes audit events until `shutdown`. Metrics go to
/// `registry`, served on the internal health listener.
pub async fn serve(
    config: ServiceConfig,
    registry: facepay_platform::MetricsRegistry,
    shutdown: ShutdownSignal,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let client = facepay_messaging::connect_with(
        facepay_messaging::ConnectOptions::new(config.nats_url.as_str())
            .tls(config.tls.clone())
            .auth(config.nats_auth.clone())
            .require_tls(config.require_tls)
            .client_name(SERVICE),
    )
    .await?;

    facepay_messaging::NatsTransport::new(client.clone())
        .ensure_audit_stream_with_replicas(config.audit_stream_replicas)
        .await?;

    let directory = facepay_store::PostgresDirectory::connect_with(
        config.database_url.expose(),
        &facepay_store::PostgresSecurity::new()
            .tls(config.database_tls.clone())
            .require_tls(config.require_tls),
    )
    .await?;

    tracing::info!("audit-service is consuming");
    run_metered(
        client,
        Arc::new(directory),
        AuditMetrics::new(&registry),
        shutdown,
    )
    .await?;

    Ok(())
}

/// The event id a row is stored under: the producer's `event_id`, or, for a producer older
/// than that field (or one sending an id the table would refuse, or one in the reserved
/// `sha256:` namespace, which would let a producer shadow a derived id), `sha256:` and the hex
/// SHA-256 of the encoded event. The derived id is the same on every redelivery of the same
/// message, so those are stored once as well.
pub fn event_id_of(event: &AuditEvent) -> String {
    let given = &event.event_id;
    let usable = !given.is_empty()
        && !given.starts_with(DERIVED_EVENT_ID_PREFIX)
        && given.len() <= AuditRecord::MAX_EVENT_ID_LENGTH
        && given.bytes().all(|byte| byte.is_ascii_graphic());

    if usable {
        return given.clone();
    }

    if !given.is_empty() {
        tracing::warn!(
            event_id_bytes = given.len(),
            "audit event id is not usable; an id is derived from the event"
        );
    }

    format!(
        "{DERIVED_EVENT_ID_PREFIX}{}",
        hex_lower(&Sha256::digest(event.encode_to_vec()))
    )
}

/// Converts an event to a table row. `None` when the event is unusable (no valid request id
/// or kind): such an event is logged and dropped, never retried forever.
pub fn to_record(event: &AuditEvent) -> Option<AuditRecord> {
    let envelope = event.envelope.as_ref()?;
    let request_id = Uuid::parse_str(&envelope.request_id).ok()?;
    let kind = match EventKind::try_from(event.kind).ok()? {
        EventKind::Identification => "identification",
        EventKind::Enrollment => "enrollment",
        EventKind::Revocation => "revocation",
        EventKind::Erasure => "erasure",
        EventKind::AccessDenied => "access_denied",
        EventKind::Payment => "payment",
        EventKind::TerminalAdmin => "terminal_admin",
        EventKind::Unspecified => return None,
    };
    let id = |text: &str| Uuid::parse_str(text).ok();
    let text = |value: &str| (!value.is_empty()).then(|| value.to_owned());

    Some(AuditRecord {
        event_id: event_id_of(event),
        request_id,
        kind: kind.to_owned(),
        tenant_id: id(&event.tenant_id),
        terminal_id: id(&event.terminal_id),
        user_id: id(&event.user_id),
        template_id: id(&event.template_id),
        decision: decision_name(event.decision).map(str::to_owned),
        reason: text(&event.reason),
        model_id: event.model.as_ref().and_then(|m| text(&m.model_id)),
        model_version: event.model.as_ref().and_then(|m| text(&m.model_version)),
        score: (event.score != 0.0).then_some(event.score),
        liveness: liveness_name(event.liveness).map(str::to_owned),
        latency_ms: i32::try_from(event.latency_ms).ok(),
        occurred_at_unix: event.occurred_at.as_ref().map_or(0, |t| t.seconds),
    })
}

fn decision_name(value: i32) -> Option<&'static str> {
    match Decision::try_from(value).ok()? {
        Decision::Matched => Some("matched"),
        Decision::NotFound => Some("not_found"),
        Decision::Ambiguous => Some("ambiguous"),
        Decision::LivenessFailed => Some("liveness_failed"),
        Decision::QualityRejected => Some("quality_rejected"),
        Decision::ModelIncompatible => Some("model_incompatible"),
        Decision::Unspecified => None,
    }
}

fn liveness_name(value: i32) -> Option<&'static str> {
    match LivenessVerdict::try_from(value).ok()? {
        LivenessVerdict::Live => Some("live"),
        LivenessVerdict::Spoof => Some("spoof"),
        LivenessVerdict::Uncertain => Some("uncertain"),
        LivenessVerdict::Unspecified => None,
    }
}

/// Consumes the audit stream until `shutdown`, writing each event through `directory`.
/// A message is acknowledged only after its row is stored, so a database outage delays
/// events instead of losing them.
pub async fn run(
    client: async_nats::Client,
    directory: Arc<dyn Directory>,
    shutdown: ShutdownSignal,
) -> Result<(), MessagingError> {
    run_metered(client, directory, AuditMetrics::detached(), shutdown).await
}

/// [`run`], counting stored, failed and dropped events into `metrics`.
pub async fn run_metered(
    client: async_nats::Client,
    directory: Arc<dyn Directory>,
    metrics: AuditMetrics,
    shutdown: ShutdownSignal,
) -> Result<(), MessagingError> {
    let audit = JetStreamStream::AUDIT;
    let stream = jetstream::new(client)
        .get_stream(audit.name())
        .await
        .map_err(|error| MessagingError::JetStream(error.to_string()))?;
    let consumer = stream
        .get_or_create_consumer(
            CONSUMER,
            pull::Config {
                durable_name: Some(CONSUMER.to_owned()),
                ack_wait: CONSUMER_ACK_WAIT,
                ..pull::Config::default()
            },
        )
        .await
        .map_err(|error| MessagingError::JetStream(error.to_string()))?;
    let mut messages = consumer
        .messages()
        .await
        .map_err(|error| MessagingError::JetStream(error.to_string()))?;
    let stop = shutdown.wait();

    tokio::pin!(stop);

    loop {
        tokio::select! {
            () = &mut stop => return Ok(()),
            next = messages.next() => {
                let message = match next {
                    Some(Ok(message)) => message,
                    Some(Err(error)) => {
                        return Err(MessagingError::JetStream(format!(
                            "the audit stream consumer failed: {error}"
                        )));
                    }
                    None => {
                        return Err(MessagingError::JetStream(
                            "the audit stream consumer ended".to_owned(),
                        ));
                    }
                };

                let answered = settle(&message, &directory, &metrics).await;

                answer(&message, answered).await;
            }
        }
    }
}

/// Stores the event of one message and says how the stream is to be answered: acknowledged
/// once its row exists or it can never be used, terminated when the table refuses it for good,
/// offered again later when the table cannot take it now.
async fn settle(
    message: &jetstream::Message,
    directory: &Arc<dyn Directory>,
    metrics: &AuditMetrics,
) -> AckKind {
    let started = Instant::now();
    let Some(record) = AuditEvent::decode(message.payload.clone())
        .ok()
        .as_ref()
        .and_then(to_record)
    else {
        metrics.dropped();
        tracing::warn!(
            elapsed_ms = elapsed_ms(started),
            outcome = "dropped",
            "unusable audit event dropped"
        );

        return AckKind::Ack;
    };
    let meta = EventMeta {
        request_id: record.request_id,
        event_id: record.event_id.clone(),
        kind: record.kind.clone(),
        decision: record.decision.clone().unwrap_or_default(),
    };
    let store = |row: AuditRecord| {
        let directory = Arc::clone(directory);

        async move { directory.record_audit(&row).await }
    };
    let persisted = persist(record, store).await;

    record_settlement(message, &meta, persisted, metrics, elapsed_ms(started))
}

struct EventMeta {
    request_id: Uuid,
    event_id: String,
    kind: String,
    decision: String,
}

fn record_settlement(
    message: &jetstream::Message,
    meta: &EventMeta,
    persisted: Persisted,
    metrics: &AuditMetrics,
    elapsed_ms: u64,
) -> AckKind {
    let (request_id, event_id, kind, decision) = (
        meta.request_id,
        meta.event_id.as_str(),
        meta.kind.as_str(),
        meta.decision.as_str(),
    );

    match persisted {
        Persisted::Stored => {
            metrics.stored(kind);
            tracing::info!(%request_id, event_id, kind, decision, outcome = "stored", elapsed_ms, "audit event stored");

            AckKind::Ack
        }
        Persisted::Duplicate => {
            metrics.duplicate();
            tracing::info!(%request_id, event_id, kind, decision, outcome = "duplicate", elapsed_ms, "audit event already stored; acknowledged without a second row");

            AckKind::Ack
        }
        Persisted::StoredUnreferenced => {
            metrics.unreferenced();
            tracing::error!(%request_id, event_id, kind, decision, outcome = "unreferenced", elapsed_ms, "audit event named ids the database does not know; stored without them, with the ids in its reason");

            AckKind::Ack
        }
        Persisted::Refused(error) => {
            metrics.refused();
            tracing::error!(%request_id, event_id, kind, decision, outcome = "refused", elapsed_ms, error, "audit event refused for good; terminated, not redelivered");

            AckKind::Term
        }
        Persisted::Retry(error) => {
            metrics.store_failed();

            let delay = retry_delay(message.info().map_or(1, |info| info.delivered));

            tracing::error!(%request_id, event_id, kind, decision, outcome = "retry", elapsed_ms, error, ?delay, "audit event not stored; it will be redelivered");

            AckKind::Nak(Some(delay))
        }
    }
}

fn elapsed_ms(started: Instant) -> u64 {
    u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// Answers the stream for one message. A lost answer only means the message may come again, and
/// its event id makes a second delivery harmless, so the failure is logged, not fatal.
async fn answer(
    message: &jetstream::Message,
    kind: AckKind,
) {
    if let Err(error) = message.ack_with(kind).await {
        tracing::warn!(%error, "the audit stream did not get the answer for a message; it may come again");
    }
}

/// How long to wait before the stream offers a message again after the table could not take it:
/// one second, doubling with each attempt, never more than a minute. A message the table cannot
/// take today must not be offered again at once and hold up the messages behind it.
fn retry_delay(delivered: i64) -> Duration {
    let max = i64::from(MAX_RETRY_DOUBLINGS);
    let doublings =
        u32::try_from(delivered.saturating_sub(1).clamp(0, max)).unwrap_or(MAX_RETRY_DOUBLINGS);

    Duration::from_secs(1 << doublings).min(MAX_RETRY_DELAY)
}

#[cfg(test)]
mod tests {
    use super::*;
    use facepay_platform::testing::TestLogging;
    use facepay_proto::facepay::common::v1::Envelope;
    use facepay_proto::facepay::common::v1::ModelRef;

    fn event() -> AuditEvent {
        AuditEvent {
            envelope: Some(Envelope::new(&Uuid::new_v4().to_string(), "gateway")),
            kind: EventKind::Identification as i32,
            tenant_id: Uuid::new_v4().to_string(),
            decision: Decision::Matched as i32,
            reason: "MATCH".to_owned(),
            model: Some(ModelRef {
                model_id: "m".to_owned(),
                model_version: "1".to_owned(),
                dimension: 4,
            }),
            score: 0.97,
            liveness: LivenessVerdict::Live as i32,
            latency_ms: 120,
            ..AuditEvent::default()
        }
    }

    #[test]
    fn the_wait_before_a_second_try_doubles_and_stops_at_a_minute() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let waits: Vec<u64> = [-3, 0, 1, 2, 3, 4, 5, 6, 7, 1_000]
            .into_iter()
            .map(|delivered| retry_delay(delivered).as_secs())
            .collect();

        assert_eq!(waits, [1, 1, 1, 2, 4, 8, 16, 32, 60, 60]);
    }

    #[test]
    fn a_complete_event_becomes_a_row() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let record = to_record(&event()).unwrap();

        assert_eq!(record.kind, "identification");
        assert_eq!(record.decision.as_deref(), Some("matched"));
        assert_eq!(record.liveness.as_deref(), Some("live"));
        assert_eq!(record.model_id.as_deref(), Some("m"));
        assert_eq!(record.model_version.as_deref(), Some("1"));
        assert_eq!(record.score.map(f32::to_bits), Some(0.97_f32.to_bits()));
        assert_eq!(record.latency_ms, Some(120));
        assert_eq!(record.occurred_at_unix, 0);
        assert!(record.terminal_id.is_none());
    }

    #[test]
    fn the_producer_event_id_is_kept() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let mut given = event();

        given.event_id = "0b6b2f0e-6a5c-4f0e-9d1c-1c1d3b6f9a10:payment:settled".to_owned();

        assert_eq!(to_record(&given).unwrap().event_id, given.event_id);
    }

    #[test]
    fn an_event_without_an_id_gets_one_derived_from_its_bytes() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let legacy = event();
        let first = to_record(&legacy).unwrap().event_id;
        let again = to_record(&legacy.clone()).unwrap().event_id;
        let other = to_record(&event()).unwrap().event_id;

        assert!(first.starts_with("sha256:"));
        assert_eq!(first.len(), 7 + 64);
        assert_eq!(first, again, "a redelivery gets the same id");
        assert_ne!(first, other, "another event gets another id");
    }

    #[test]
    fn an_id_spoofing_the_reserved_sha256_prefix_is_replaced_deterministically() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let spoofed = format!("sha256:{}", "0".repeat(64));
        let mut given = event();

        given.event_id.clone_from(&spoofed);

        let first = event_id_of(&given);
        let retry = event_id_of(&given.clone());

        assert!(first.starts_with("sha256:"));
        assert_eq!(first.len(), 7 + 64);
        assert_ne!(first, spoofed, "a caller cannot forge a derived id");
        assert_eq!(first, retry, "retries derive the same id");
    }

    #[test]
    fn valid_boundary_event_id_is_kept_and_invalid_ids_are_replaced() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let exact_max = "a".repeat(AuditRecord::MAX_EVENT_ID_LENGTH);
        let mut max_event = event();

        max_event.event_id.clone_from(&exact_max);

        assert_eq!(event_id_of(&max_event), exact_max);

        for bad in [
            "a".repeat(AuditRecord::MAX_EVENT_ID_LENGTH + 1),
            "with space".to_owned(),
            "with\ttab".to_owned(),
            "line\nbreak".to_owned(),
            "nul\x00byte".to_owned(),
            "ctrl\x1fchar".to_owned(),
            "del\x7fchar".to_owned(),
            "non-ascii-\u{00e9}".to_owned(),
            "sha256:forged".to_owned(),
        ] {
            let mut given = event();

            given.event_id.clone_from(&bad);

            let derived = event_id_of(&given);

            assert!(derived.starts_with("sha256:"), "{bad:?}");
            assert_eq!(derived.len(), 7 + 64, "{bad:?}");
            assert_ne!(derived, bad, "{bad:?}");
            assert_eq!(derived, event_id_of(&given), "deterministic for {bad:?}");
        }
    }

    #[test]
    fn unusable_events_are_dropped() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let mut no_request = event();

        no_request.envelope = Some(Envelope::new("not-a-uuid", "g"));

        let mut no_kind = event();

        no_kind.kind = EventKind::Unspecified as i32;

        let mut unknown_kind = event();

        unknown_kind.kind = 999;

        assert!(to_record(&no_request).is_none());
        assert!(to_record(&no_kind).is_none());
        assert!(to_record(&unknown_kind).is_none());
        assert!(to_record(&AuditEvent::default()).is_none());
    }

    #[test]
    fn every_event_kind_maps_and_optional_fields_tolerate_malformed_values() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let cases = [
            (EventKind::Identification, "identification"),
            (EventKind::Enrollment, "enrollment"),
            (EventKind::Revocation, "revocation"),
            (EventKind::Erasure, "erasure"),
            (EventKind::AccessDenied, "access_denied"),
            (EventKind::Payment, "payment"),
            (EventKind::TerminalAdmin, "terminal_admin"),
        ];

        for (kind, expected) in cases {
            let mut given = event();

            given.kind = kind as i32;

            assert_eq!(to_record(&given).unwrap().kind, expected);
        }

        let mut messy = event();

        messy.tenant_id = "not-a-uuid".to_owned();
        messy.terminal_id = "bad".to_owned();
        messy.user_id = "bad".to_owned();
        messy.template_id = "bad".to_owned();
        messy.score = 0.0;
        messy.reason = String::new();
        messy.model = Some(ModelRef {
            model_id: String::new(),
            model_version: String::new(),
            dimension: 0,
        });
        messy.latency_ms = u32::MAX;
        messy.occurred_at = Some(facepay_proto::Timestamp {
            seconds: 1_800_000_000,
            nanos: 0,
        });

        let record = to_record(&messy).unwrap();

        assert!(record.tenant_id.is_none());
        assert!(record.terminal_id.is_none());
        assert!(record.user_id.is_none());
        assert!(record.template_id.is_none());
        assert!(record.score.is_none());
        assert!(record.reason.is_none());
        assert!(record.model_id.is_none());
        assert!(record.model_version.is_none());
        assert!(record.latency_ms.is_none());
        assert_eq!(record.occurred_at_unix, 1_800_000_000);
    }

    #[test]
    fn every_decision_and_liveness_has_a_database_name() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        for decision in [
            Decision::Matched,
            Decision::NotFound,
            Decision::Ambiguous,
            Decision::LivenessFailed,
            Decision::QualityRejected,
            Decision::ModelIncompatible,
        ] {
            assert!(decision_name(decision as i32).is_some());
        }

        assert!(decision_name(Decision::Unspecified as i32).is_none());
        assert_eq!(decision_name(99), None);
        assert_eq!(liveness_name(LivenessVerdict::Live as i32), Some("live"));
        assert_eq!(liveness_name(LivenessVerdict::Spoof as i32), Some("spoof"));
        assert_eq!(
            liveness_name(LivenessVerdict::Uncertain as i32),
            Some("uncertain")
        );
        assert_eq!(liveness_name(LivenessVerdict::Unspecified as i32), None);
        assert_eq!(liveness_name(99), None);
    }
}
