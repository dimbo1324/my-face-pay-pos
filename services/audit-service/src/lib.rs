//! Writes every audit event from the JetStream stream `AUDIT` into the append-only
//! `audit_events` table. Events carry no biometric data by construction.

mod metrics;

use async_nats::jetstream;
use async_nats::jetstream::consumer::pull;
use facepay_messaging::MessagingError;
use facepay_platform::ShutdownSignal;
use facepay_proto::JetStreamStream;
use facepay_proto::facepay::audit::v1::AuditEvent;
use facepay_proto::facepay::audit::v1::EventKind;
use facepay_proto::facepay::common::v1::Decision;
use facepay_proto::facepay::common::v1::LivenessVerdict;
use facepay_store::AuditRecord;
use facepay_store::Directory;
use futures::StreamExt;
pub use metrics::AuditMetrics;
use prost::Message;
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

pub const SERVICE: &str = "audit-service";

const CONSUMER: &str = "audit-writer";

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
        EventKind::Unspecified => return None,
    };
    let id = |text: &str| Uuid::parse_str(text).ok();
    let text = |value: &str| (!value.is_empty()).then(|| value.to_owned());

    Some(AuditRecord {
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
                ack_wait: Duration::from_secs(30),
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
                let Some(Ok(message)) = next else { return Ok(()) };

                let record = AuditEvent::decode(message.payload.clone()).ok().as_ref().and_then(to_record);

                if let Some(record) = record {
                    match directory.record_audit(&record).await {
                        Ok(()) => {
                            metrics.stored(&record.kind);
                            tracing::info!(request_id = %record.request_id, kind = record.kind, "audit event stored");

                            let _ = message.ack().await;
                        }
                        Err(error) => {
                            metrics.store_failed();
                            tracing::error!(%error, "audit event not stored; it will be redelivered");
                        }
                    }
                } else {
                    metrics.dropped();
                    tracing::warn!("unusable audit event dropped");

                    let _ = message.ack().await;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
    fn a_complete_event_becomes_a_row() {
        let record = to_record(&event()).unwrap();

        assert_eq!(record.kind, "identification");
        assert_eq!(record.decision.as_deref(), Some("matched"));
        assert_eq!(record.liveness.as_deref(), Some("live"));
        assert_eq!(record.model_id.as_deref(), Some("m"));
        assert_eq!(record.latency_ms, Some(120));
        assert!(record.terminal_id.is_none());
    }

    #[test]
    fn unusable_events_are_dropped() {
        let mut no_request = event();

        no_request.envelope = Some(Envelope::new("not-a-uuid", "g"));

        let mut no_kind = event();

        no_kind.kind = EventKind::Unspecified as i32;

        assert!(to_record(&no_request).is_none());
        assert!(to_record(&no_kind).is_none());
        assert!(to_record(&AuditEvent::default()).is_none());
    }

    #[test]
    fn every_decision_and_liveness_has_a_database_name() {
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
        assert_eq!(liveness_name(LivenessVerdict::Spoof as i32), Some("spoof"));
        assert_eq!(
            liveness_name(LivenessVerdict::Uncertain as i32),
            Some("uncertain")
        );
        assert_eq!(liveness_name(99), None);
    }
}
