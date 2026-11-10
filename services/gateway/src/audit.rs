//! How the gateway hands audit events to the audit stream. The terminal API and the bank
//! channel share one publisher, so both follow the same three policies:
//!
//! - `required`: the operation must not go ahead, or be reported as done, without a stored event;
//!   an error is returned and the caller refuses.
//! - `durable`: written after something irrevocable happened; an event the stream does not
//!   acknowledge goes to the audit outbox and is delivered later under the same event id.
//! - `best_effort`: refusals (`ACCESS_DENIED`); a failure is logged as an error and the event never
//!   enters the outbox, so a flood of refusals cannot fill it.
//!
//! Every event gets a server-side event id here, written into the event itself
//! (`AuditEvent.event_id`) and used as the stream's `Nats-Msg-Id`; audit-service stores an
//! event id once.

use crate::audit_outbox::AuditOutbox;
use crate::metrics::GatewayMetrics;
use facepay_messaging::Bus;
use facepay_messaging::MessagingError;
use facepay_proto::Subject;
use facepay_proto::facepay::audit::v1::AuditEvent;
use facepay_proto::facepay::audit::v1::EventKind;
use std::sync::Arc;
use std::time::Instant;
use uuid::Uuid;

/// Tries an audit event this many times before giving up: the second try costs little and is
/// safe, the stream drops duplicates.
const AUDIT_ATTEMPTS: u32 = 2;

/// Publishes audit events with acknowledgement and keeps the unacknowledged durable ones in
/// the outbox.
pub(crate) struct AuditPublisher {
    bus: Bus,
    outbox: Arc<AuditOutbox>,
    metrics: GatewayMetrics,
}

impl std::fmt::Debug for AuditPublisher {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter.write_str("AuditPublisher")
    }
}

impl AuditPublisher {
    pub(crate) fn new(
        bus: Bus,
        outbox: Arc<AuditOutbox>,
    ) -> Self {
        Self {
            bus,
            outbox,
            metrics: GatewayMetrics::detached(),
        }
    }

    /// Counts the events that could not be acknowledged after every try.
    #[must_use]
    pub(crate) fn with_metrics(
        mut self,
        metrics: GatewayMetrics,
    ) -> Self {
        self.metrics = metrics;
        self
    }

    pub(crate) fn outbox(&self) -> &Arc<AuditOutbox> {
        &self.outbox
    }

    /// Gives the event its server-side id and latency. The id is `<server uuid>:<kind>` plus
    /// `stage` when one request leaves several events of a kind. The UUID is minted here,
    /// never taken from the caller: the stream and audit-service drop a second event with the
    /// same id, and a terminal or bank that repeats its request id must not be able to make
    /// the gateway lose the audit trail of the repeat. The caller's request id stays in the
    /// event envelope for correlation.
    pub(crate) fn stamp(
        mut event: AuditEvent,
        started: Instant,
        stage: Option<&str>,
    ) -> AuditEvent {
        event.latency_ms = u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX);

        let server_id = Uuid::new_v4();
        let kind = EventKind::try_from(event.kind)
            .map_or("unspecified", |kind| kind.as_str_name())
            .trim_start_matches("EVENT_KIND_")
            .to_ascii_lowercase();

        event.event_id = match stage {
            Some(stage) => format!("{server_id}:{kind}:{stage}"),
            None => format!("{server_id}:{kind}"),
        };

        event
    }

    /// Publishes a stamped event and waits until JetStream has stored it. The retry inside
    /// this call reuses the id, so a lost acknowledgement never writes the event twice.
    async fn publish(
        &self,
        event: &AuditEvent,
    ) -> Result<(), MessagingError> {
        let mut attempt = 1;

        loop {
            match self
                .bus
                .emit_acked(&Subject::AUDIT_EVENT, &event.event_id, event)
                .await
            {
                Ok(()) => return Ok(()),
                Err(error) if attempt < AUDIT_ATTEMPTS => {
                    tracing::warn!(%error, event_id = event.event_id, attempt, "audit event not acknowledged; retrying");

                    attempt += 1;
                }
                Err(error) => {
                    self.metrics.audit_publish_failed();

                    return Err(error);
                }
            }
        }
    }

    /// The event must be stored before the caller goes on: an error means it is not, and the
    /// caller refuses the operation.
    #[tracing::instrument(skip_all, fields(stage = stage))]
    pub(crate) async fn required(
        &self,
        event: AuditEvent,
        started: Instant,
        stage: Option<&str>,
    ) -> Result<(), MessagingError> {
        let event = Self::stamp(event, started, stage);

        self.publish(&event).await.inspect_err(|error| {
            tracing::error!(%error, event_id = event.event_id, "audit event could not be stored; the operation is refused");
        })
    }

    /// For events written after something irrevocable has already happened: the answer goes
    /// out whatever happens to the event. One that the stream does not acknowledge is handed
    /// to the audit outbox, which delivers it later under the same id; only when the outbox
    /// cannot take it either is the event lost, and that is an error in the log, never
    /// silence.
    ///
    /// This is a retry buffer, not a transactional outbox. Covered: the acknowledged publish
    /// failed twice and the outbox bucket accepted the event. Not covered: a NATS outage that
    /// also fails the stash, and a gateway crash between the action and the stash (both lose
    /// the event; the first is logged, the second cannot be).
    #[tracing::instrument(skip_all, fields(stage = stage))]
    pub(crate) async fn durable(
        &self,
        event: AuditEvent,
        started: Instant,
        stage: Option<&str>,
    ) {
        let event = Self::stamp(event, started, stage);
        let Err(error) = self.publish(&event).await else {
            return;
        };

        match self.outbox.stash(&event.event_id, &event).await {
            Ok(()) => {
                tracing::warn!(%error, event_id = event.event_id, "audit event not acknowledged; kept in the outbox for delivery");
            }
            Err(outbox_error) => {
                tracing::error!(
                    %error,
                    %outbox_error,
                    event_id = event.event_id,
                    "audit event could not be stored and could not be kept in the outbox; it is lost"
                );
            }
        }
    }

    /// For refusals: a failure is logged as an error, never swallowed silently, and the
    /// refusal still goes out. These events are not kept in the outbox.
    #[tracing::instrument(skip_all, fields(stage = stage))]
    pub(crate) async fn best_effort(
        &self,
        event: AuditEvent,
        started: Instant,
        stage: Option<&str>,
    ) {
        let event = Self::stamp(event, started, stage);

        if let Err(error) = self.publish(&event).await {
            tracing::error!(%error, event_id = event.event_id, "audit event could not be stored");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit_outbox::AuditOutboxPolicy;
    use facepay_messaging::AckFailure;
    use facepay_messaging::InMemoryOutboxStore;
    use facepay_messaging::InMemoryTransport;
    use facepay_platform::testing::TestLogging;
    use facepay_proto::facepay::common::v1::Envelope;
    use prost::Message;

    struct Rig {
        publisher: AuditPublisher,
        transport: Arc<InMemoryTransport>,
        store: Arc<InMemoryOutboxStore>,
    }

    fn rig() -> Rig {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let transport = Arc::new(InMemoryTransport::new());
        let store = Arc::new(InMemoryOutboxStore::new());
        let outbox = Arc::new(AuditOutbox::new(
            store.clone(),
            Bus::new(transport.clone()),
            Arc::new(|| 1_000),
            AuditOutboxPolicy::default(),
        ));

        Rig {
            publisher: AuditPublisher::new(Bus::new(transport.clone()), outbox),
            transport,
            store,
        }
    }

    fn event(kind: EventKind) -> AuditEvent {
        AuditEvent {
            envelope: Some(Envelope::new(
                "2c5ea4c0-4067-4f6b-9ad0-1b2d0f1f6c11",
                "gateway",
            )),
            kind: kind as i32,
            ..AuditEvent::default()
        }
    }

    fn published(transport: &InMemoryTransport) -> Vec<AuditEvent> {
        transport
            .published()
            .iter()
            .map(|(_, payload)| AuditEvent::decode(payload.clone()).unwrap())
            .collect()
    }

    #[test]
    fn the_event_id_is_minted_by_the_server_and_written_into_the_event() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let plain = AuditPublisher::stamp(event(EventKind::Erasure), Instant::now(), None);
        let staged =
            AuditPublisher::stamp(event(EventKind::Payment), Instant::now(), Some("settled"));
        let (uuid, kind) = plain.event_id.split_once(':').unwrap();

        assert!(Uuid::parse_str(uuid).is_ok());
        assert_ne!(uuid, "2c5ea4c0-4067-4f6b-9ad0-1b2d0f1f6c11");
        assert_eq!(kind, "erasure");
        assert!(staged.event_id.ends_with(":payment:settled"));
        assert_ne!(
            AuditPublisher::stamp(event(EventKind::Erasure), Instant::now(), None).event_id,
            plain.event_id
        );
    }

    #[tokio::test]
    async fn a_durable_event_the_stream_refuses_waits_in_the_outbox_under_its_own_id() {
        let rig = rig();

        rig.transport.fail_next_acks(2, AckFailure::Refused);
        rig.publisher
            .durable(event(EventKind::Enrollment), Instant::now(), None)
            .await;

        let ids = rig.store.ids();

        assert_eq!(ids.len(), 1);
        assert!(ids[0].ends_with(":enrollment"));

        let (_stop, signal) = facepay_platform::ShutdownSignal::manual();
        let report = rig.publisher.outbox().drain_once(&signal).await;
        let stored = published(&rig.transport);

        assert_eq!(report.delivered, 1);
        assert_eq!(stored.len(), 1);
        assert_eq!(
            stored[0].event_id, ids[0],
            "the outbox delivers the same id"
        );
    }

    #[tokio::test]
    async fn a_required_event_the_stream_refuses_is_an_error_and_not_kept() {
        let rig = rig();

        rig.transport.fail_next_acks(2, AckFailure::Refused);

        assert!(
            rig.publisher
                .required(event(EventKind::Identification), Instant::now(), None)
                .await
                .is_err()
        );
        assert_eq!(rig.store.ids().len(), 0);
    }

    #[tokio::test]
    async fn a_refusal_is_never_kept_in_the_outbox() {
        let rig = rig();

        rig.transport.fail_next_acks(2, AckFailure::Refused);
        rig.publisher
            .best_effort(event(EventKind::AccessDenied), Instant::now(), None)
            .await;

        assert_eq!(rig.store.ids().len(), 0);
        assert_eq!(rig.transport.published().len(), 0);
    }

    #[tokio::test]
    async fn the_published_event_carries_the_id_it_was_published_under() {
        let rig = rig();

        rig.publisher
            .durable(event(EventKind::Enrollment), Instant::now(), None)
            .await;

        let stored = published(&rig.transport);

        assert_eq!(stored.len(), 1);
        assert!(stored[0].event_id.ends_with(":enrollment"));
    }
}
