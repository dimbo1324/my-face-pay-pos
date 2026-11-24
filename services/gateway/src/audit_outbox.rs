//! The audit outbox: audit events whose acknowledged publish failed after something
//! irrevocable had happened (an enrollment, a payment result) are kept in a durable store and
//! delivered later, under the same event id, until the audit stream has acknowledged them.
//!
//! Only the encoded audit event is stored: no request body, crop or embedding exists in it.
//!
//! What this is, and is not. The outbox is a retry buffer, not a transactional outbox. An
//! event is stashed only after the acknowledged publish has failed (twice, see
//! `audit_durable`), so it covers a transient audit-stream outage that ends while the gateway
//! keeps running or restarts cleanly. It does not cover: a NATS outage that also fails the
//! stash (the bucket lives in the same NATS), where the event is lost and reported loudly; a
//! gateway crash between the irrevocable action and the stash, where the event is lost
//! silently. Delivery is at-least-once; audit-service stores an event id once, so a redelivered
//! event never becomes a second row, even after the stream's duplicate window.
//!
//! A pass handles at most `batch_size` entries in key order. Listing the keys is O(n) in the
//! number of entries, which the bucket's size limit bounds. An entry that does not decode can
//! never succeed, so it is moved to a dead-letter key and does not hold up the entries behind
//! it. A publish that is merely not acknowledged is indistinguishable from an outage, so it is
//! retried, never dead-lettered.

use crate::metrics::OutboxMetrics;
use crate::service::Clock;
use facepay_messaging::Bus;
use facepay_messaging::MessagingError;
use facepay_messaging::OutboxItem;
use facepay_messaging::OutboxStore;
use facepay_platform::ShutdownSignal;
use facepay_proto::Subject;
use facepay_proto::facepay::audit::v1::AuditEvent;
use prost::Message;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Notify;
use tokio::task::JoinHandle;

/// A pass gives up after this many events in a row were not acknowledged: the stream is most
/// likely unreachable, and trying every remaining event would only add load.
const MAX_CONSECUTIVE_FAILURES: u32 = 3;

/// The audit stream drops a repeated message id for this long (one hour). An event that has
/// waited longer means the stream has been failing for that long, which is reported as an error.
const DUPLICATE_WINDOW_SECONDS: i64 = 3600;

/// How the drain task paces itself.
#[derive(Debug, Clone, Copy)]
pub struct AuditOutboxPolicy {
    /// The wait after the first failed pass; it doubles with every further failed pass.
    pub initial_backoff: Duration,
    /// The longest wait between two failed passes.
    pub max_backoff: Duration,
    /// How long to wait when nothing is pending before looking again, in case another gateway
    /// instance left events behind. A new event wakes the task earlier.
    pub idle_interval: Duration,
    /// Events handled per pass.
    pub batch_size: usize,
}

impl Default for AuditOutboxPolicy {
    fn default() -> Self {
        Self {
            initial_backoff: Duration::from_secs(1),
            max_backoff: Duration::from_secs(300),
            idle_interval: Duration::from_secs(300),
            batch_size: 256,
        }
    }
}

/// Exponential delay between failed passes, capped.
#[derive(Debug)]
struct Backoff {
    initial: Duration,
    max: Duration,
    failures: u32,
}

impl Backoff {
    fn new(policy: &AuditOutboxPolicy) -> Self {
        Self {
            initial: policy.initial_backoff,
            max: policy.max_backoff,
            failures: 0,
        }
    }

    fn next_delay(&mut self) -> Duration {
        let factor = 2_u32.saturating_pow(self.failures.min(24));
        let delay = self.initial.saturating_mul(factor).min(self.max);

        self.failures = self.failures.saturating_add(1);

        delay
    }

    fn reset(&mut self) {
        self.failures = 0;
    }
}

/// What one pass over the outbox did.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct DrainReport {
    /// Events the stream acknowledged and that left the outbox.
    pub delivered: usize,
    /// Events that stayed because the publish or the removal failed.
    pub failed: usize,
    /// Entries moved to the dead-letter area in this pass because they do not decode.
    pub dead_lettered: usize,
    /// Dead-lettered entries kept for an operator after the pass (all passes so far).
    pub dead: usize,
    /// Events still waiting after the pass.
    pub pending: usize,
    /// The age of the oldest event still waiting, from the moment it was created.
    pub oldest_age_seconds: Option<i64>,
    /// The pass stopped early because the service is shutting down.
    pub interrupted: bool,
    /// The outbox could not be read at all.
    pub unreadable: bool,
}

impl DrainReport {
    fn healthy(&self) -> bool {
        !self.unreadable && self.failed == 0
    }
}

enum Delivery {
    Delivered,
    Failed,
    DeadLettered,
    Interrupted,
}

/// Stores undelivered audit events and drains them to the audit stream.
pub struct AuditOutbox {
    store: Arc<dyn OutboxStore>,
    bus: Bus,
    clock: Clock,
    policy: AuditOutboxPolicy,
    wake: Notify,
    metrics: OutboxMetrics,
}

impl std::fmt::Debug for AuditOutbox {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter.write_str("AuditOutbox")
    }
}

impl AuditOutbox {
    pub fn new(
        store: Arc<dyn OutboxStore>,
        bus: Bus,
        clock: Clock,
        policy: AuditOutboxPolicy,
    ) -> Self {
        Self {
            store,
            bus,
            clock,
            policy,
            wake: Notify::new(),
            metrics: OutboxMetrics::detached(),
        }
    }

    /// Reports the outbox size and the age of its oldest event after every drain pass.
    #[must_use]
    pub(crate) fn with_metrics(
        mut self,
        metrics: OutboxMetrics,
    ) -> Self {
        self.metrics = metrics;
        self
    }

    /// Keeps `event` for later delivery under `event_id`, the id the failed publish used. An
    /// error means the event is stored nowhere and the caller must say so loudly.
    #[tracing::instrument(skip_all, fields(event_id = event_id))]
    pub async fn stash(
        &self,
        event_id: &str,
        event: &AuditEvent,
    ) -> Result<(), MessagingError> {
        self.store.put(event_id, event.encode_to_vec()).await?;
        self.wake.notify_one();

        Ok(())
    }

    /// Starts the drain task. It delivers what an earlier run left behind at once, then
    /// whatever is stashed, and stops when `shutdown` fires. What is still pending stays in
    /// the store for the next run.
    pub fn spawn_drain(
        self: &Arc<Self>,
        shutdown: ShutdownSignal,
    ) -> JoinHandle<()> {
        let outbox = Arc::clone(self);

        tokio::spawn(async move { outbox.drain_until(shutdown).await })
    }

    async fn drain_until(
        &self,
        shutdown: ShutdownSignal,
    ) {
        let mut backoff = Backoff::new(&self.policy);

        tracing::info!("audit outbox drain started");

        loop {
            let report = self.drain_once(&shutdown).await;

            self.metrics.drained(&report);

            if report.interrupted {
                break;
            }

            let healthy = report.healthy();
            let wait = match (healthy, report.pending) {
                (true, 0) => {
                    backoff.reset();

                    self.policy.idle_interval
                }
                (true, _) => {
                    backoff.reset();

                    Duration::ZERO
                }
                (false, _) => backoff.next_delay(),
            };

            tokio::select! {
                () = shutdown.clone().wait() => break,
                () = tokio::time::sleep(wait) => {}
                () = self.wake.notified(), if healthy => {
                    tokio::select! {
                        () = shutdown.clone().wait() => break,
                        () = tokio::time::sleep(self.policy.initial_backoff) => {}
                    }
                }
            }
        }

        tracing::info!("audit outbox drain stopped");
    }

    /// One pass: publishes up to a batch of waiting events and removes each one only after the
    /// stream has acknowledged it. Gives up early after repeated failures or on shutdown.
    #[tracing::instrument(skip_all)]
    pub async fn drain_once(
        &self,
        shutdown: &ShutdownSignal,
    ) -> DrainReport {
        let mut report = DrainReport::default();
        let page = match self.store.pending(self.policy.batch_size).await {
            Ok(page) => page,
            Err(error) => {
                tracing::error!(%error, "audit outbox cannot be read; undelivered audit events may be waiting");

                report.unreadable = true;

                return report;
            }
        };
        let mut oldest: Option<i64> = None;
        let mut consecutive_failures = 0;
        let mut stopped = false;

        for item in page.items {
            if stopped {
                Self::note_oldest(&mut oldest, &item);

                continue;
            }

            match self.deliver(&item, shutdown).await {
                Delivery::Delivered => {
                    report.delivered += 1;
                    consecutive_failures = 0;
                }
                Delivery::DeadLettered => report.dead_lettered += 1,
                Delivery::Failed => {
                    report.failed += 1;
                    consecutive_failures += 1;
                    stopped = consecutive_failures >= MAX_CONSECUTIVE_FAILURES;

                    Self::note_oldest(&mut oldest, &item);
                }
                Delivery::Interrupted => {
                    report.interrupted = true;
                    stopped = true;

                    Self::note_oldest(&mut oldest, &item);
                }
            }
        }

        report.dead = page.dead + report.dead_lettered;
        report.pending = page
            .total
            .saturating_sub(report.delivered + report.dead_lettered);
        report.oldest_age_seconds = oldest.map(|created| ((self.clock)() - created).max(0));
        Self::log(&report);

        report
    }

    async fn deliver(
        &self,
        item: &OutboxItem,
        shutdown: &ShutdownSignal,
    ) -> Delivery {
        let Ok(event) = AuditEvent::decode(item.payload.as_slice()) else {
            return self.dead_letter(item).await;
        };
        let published = tokio::select! {
            biased;
            () = shutdown.clone().wait() => return Delivery::Interrupted,
            result = self.bus.emit_acked(&Subject::AUDIT_EVENT, &item.id, &event) => result,
        };

        if let Err(error) = published {
            tracing::warn!(%error, event_id = item.id, "audit outbox event not acknowledged; it stays and is retried");

            return Delivery::Failed;
        }

        match self.store.remove(&item.id).await {
            Ok(()) => Delivery::Delivered,
            Err(error) => {
                tracing::error!(%error, event_id = item.id, "audit outbox event delivered but not removed; it will be published again under the same id");

                Delivery::Failed
            }
        }
    }

    async fn dead_letter(
        &self,
        item: &OutboxItem,
    ) -> Delivery {
        match self.store.quarantine(&item.id).await {
            Ok(()) => {
                tracing::error!(
                    event_id = item.id,
                    payload_bytes = item.payload.len(),
                    "an audit outbox entry is not a valid audit event; it was moved to the dead-letter area and will not be retried"
                );

                Delivery::DeadLettered
            }
            Err(error) => {
                tracing::error!(%error, event_id = item.id, "an undecodable audit outbox entry could not be dead-lettered; it will be tried again");

                Delivery::Failed
            }
        }
    }

    fn note_oldest(
        oldest: &mut Option<i64>,
        item: &OutboxItem,
    ) {
        let created = AuditEvent::decode(item.payload.as_slice())
            .ok()
            .and_then(|event| event.occurred_at)
            .map_or(0, |moment| moment.seconds);

        *oldest = Some(oldest.map_or(created, |known| known.min(created)));
    }

    fn log(report: &DrainReport) {
        if report.delivered > 0 {
            tracing::info!(
                delivered = report.delivered,
                pending = report.pending,
                "audit events delivered from the outbox"
            );
        }

        if report.dead > 0 {
            tracing::error!(
                dead = report.dead,
                "the audit outbox holds dead-lettered entries awaiting an operator"
            );
        }

        if report.pending == 0 {
            return;
        }

        let age = report.oldest_age_seconds.unwrap_or(0);

        if age > DUPLICATE_WINDOW_SECONDS {
            tracing::error!(
                pending = report.pending,
                oldest_age_seconds = age,
                failed = report.failed,
                "audit outbox holds events older than an hour; the audit stream has been failing for that long"
            );
        } else {
            tracing::warn!(
                pending = report.pending,
                oldest_age_seconds = age,
                failed = report.failed,
                "audit outbox holds undelivered events"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use facepay_messaging::AckFailure;
    use facepay_messaging::InMemoryOutboxStore;
    use facepay_messaging::InMemoryTransport;
    use facepay_messaging::OutboxPage;
    use facepay_platform::testing::TestLogging;
    use facepay_proto::facepay::audit::v1::EventKind;
    use facepay_proto::facepay::common::v1::Envelope;
    use std::pin::Pin;
    use std::sync::atomic::AtomicI64;
    use std::sync::atomic::Ordering;

    const FIRST: &str = "0b6b2f0e-6a5c-4f0e-9d1c-1c1d3b6f9a10:enrollment";

    struct Rig {
        outbox: Arc<AuditOutbox>,
        store: Arc<InMemoryOutboxStore>,
        transport: Arc<InMemoryTransport>,
        now: Arc<AtomicI64>,
    }

    fn rig() -> Rig {
        rig_with(AuditOutboxPolicy {
            initial_backoff: Duration::from_millis(5),
            max_backoff: Duration::from_millis(20),
            idle_interval: Duration::from_millis(20),
            batch_size: 100,
        })
    }

    fn rig_with(policy: AuditOutboxPolicy) -> Rig {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let store = Arc::new(InMemoryOutboxStore::new());
        let transport = Arc::new(InMemoryTransport::new());
        let now = Arc::new(AtomicI64::new(1_000));
        let clock_now = Arc::clone(&now);

        Rig {
            outbox: Arc::new(AuditOutbox::new(
                store.clone(),
                Bus::new(transport.clone()),
                Arc::new(move || clock_now.load(Ordering::SeqCst)),
                policy,
            )),
            store,
            transport,
            now,
        }
    }

    fn event(occurred_at: i64) -> AuditEvent {
        AuditEvent {
            envelope: Some(Envelope::new(
                "2c5ea4c0-4067-4f6b-9ad0-1b2d0f1f6c11",
                "gateway",
            )),
            kind: EventKind::Enrollment as i32,
            occurred_at: Some(facepay_proto::Timestamp {
                seconds: occurred_at,
                nanos: 0,
            }),
            ..AuditEvent::default()
        }
    }

    async fn eventually(mut done: impl FnMut() -> bool) {
        for _ in 0..200 {
            if done() {
                return;
            }

            tokio::time::sleep(Duration::from_millis(10)).await;
        }

        panic!("the condition never became true");
    }

    #[test]
    fn the_delay_doubles_up_to_the_cap_and_resets() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let mut backoff = Backoff::new(&AuditOutboxPolicy {
            initial_backoff: Duration::from_secs(1),
            max_backoff: Duration::from_secs(10),
            ..AuditOutboxPolicy::default()
        });
        let delays: Vec<u64> = (0..6).map(|_| backoff.next_delay().as_secs()).collect();

        assert_eq!(delays, [1, 2, 4, 8, 10, 10]);

        backoff.reset();

        assert_eq!(backoff.next_delay(), Duration::from_secs(1));
    }

    #[test]
    fn the_delay_never_overflows() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let mut backoff = Backoff::new(&AuditOutboxPolicy::default());

        for _ in 0..200 {
            assert!(backoff.next_delay() <= Duration::from_secs(300));
        }
    }

    #[tokio::test]
    async fn a_stashed_event_is_published_and_leaves_the_outbox() {
        let rig = rig();
        let (_stop, signal) = ShutdownSignal::manual();

        rig.outbox.stash(FIRST, &event(1_000)).await.unwrap();

        let report = rig.outbox.drain_once(&signal).await;

        assert_eq!((report.delivered, report.pending, report.failed), (1, 0, 0));
        assert_eq!(rig.store.ids().len(), 0);
        assert_eq!(rig.transport.published().len(), 1);
    }

    #[tokio::test]
    async fn the_event_stays_until_the_stream_acknowledges_it() {
        let rig = rig();
        let (_stop, signal) = ShutdownSignal::manual();

        rig.outbox.stash(FIRST, &event(1_000)).await.unwrap();
        rig.transport.fail_next_acks(2, AckFailure::Refused);

        let refused = rig.outbox.drain_once(&signal).await;
        let lost = rig.outbox.drain_once(&signal).await;

        assert_eq!(
            (refused.delivered, refused.failed, refused.pending),
            (0, 1, 1)
        );
        assert_eq!((lost.delivered, lost.failed, lost.pending), (0, 1, 1));
        assert!(!refused.healthy());
        assert_eq!(rig.store.ids(), [FIRST]);
        assert_eq!(rig.transport.published().len(), 0);

        let delivered = rig.outbox.drain_once(&signal).await;

        assert_eq!(
            (delivered.delivered, delivered.failed, delivered.pending),
            (1, 0, 0)
        );
        assert!(delivered.healthy());
        assert_eq!(rig.store.ids().len(), 0);
        assert_eq!(rig.transport.published().len(), 1);
    }

    #[tokio::test]
    async fn every_retry_uses_the_same_event_id() {
        let rig = rig();
        let (_stop, signal) = ShutdownSignal::manual();

        rig.outbox.stash(FIRST, &event(1_000)).await.unwrap();
        rig.transport.fail_next_acks(2, AckFailure::AckLost);

        let first = rig.outbox.drain_once(&signal).await;
        let second = rig.outbox.drain_once(&signal).await;
        let third = rig.outbox.drain_once(&signal).await;

        assert_eq!((first.failed, second.failed, third.delivered), (1, 1, 1));
        assert_eq!(
            rig.transport.published().len(),
            1,
            "the stream stored the event once although it was published three times"
        );
        assert_eq!(rig.store.ids().len(), 0);
    }

    #[tokio::test]
    async fn a_delivered_event_that_cannot_be_removed_is_published_again_without_a_copy() {
        let rig = rig();
        let (_stop, signal) = ShutdownSignal::manual();

        rig.outbox.stash(FIRST, &event(1_000)).await.unwrap();
        rig.store.fail_next_removes(1);

        let first = rig.outbox.drain_once(&signal).await;
        let second = rig.outbox.drain_once(&signal).await;

        assert_eq!((first.delivered, first.failed), (0, 1));
        assert_eq!(second.delivered, 1);
        assert_eq!(rig.transport.published().len(), 1);
        assert_eq!(rig.store.ids().len(), 0);
    }

    #[tokio::test]
    async fn the_age_of_the_oldest_waiting_event_is_reported() {
        let rig = rig();
        let (_stop, signal) = ShutdownSignal::manual();

        rig.outbox.stash(FIRST, &event(1_000)).await.unwrap();
        rig.outbox
            .stash(
                "0b6b2f0e-6a5c-4f0e-9d1c-1c1d3b6f9a11:payment:settled",
                &event(1_030),
            )
            .await
            .unwrap();
        rig.transport.fail_next_acks(10, AckFailure::Refused);
        rig.now.store(1_090, Ordering::SeqCst);

        let report = rig.outbox.drain_once(&signal).await;

        assert_eq!(report.pending, 2);
        assert_eq!(report.oldest_age_seconds, Some(90));
    }

    #[tokio::test]
    async fn a_pass_gives_up_after_repeated_failures() {
        let rig = rig();
        let (_stop, signal) = ShutdownSignal::manual();

        for index in 0..5 {
            rig.outbox
                .stash(
                    &format!("0b6b2f0e-6a5c-4f0e-9d1c-1c1d3b6f9a1{index}:enrollment"),
                    &event(1_000),
                )
                .await
                .unwrap();
        }

        rig.transport.fail_next_acks(100, AckFailure::Refused);

        let report = rig.outbox.drain_once(&signal).await;

        assert_eq!(report.failed, 3, "the remaining events were not tried");
        assert_eq!(report.pending, 5);
    }

    #[tokio::test]
    async fn an_entry_that_is_not_an_audit_event_is_dead_lettered_and_does_not_block_the_rest() {
        let rig = rig();
        let (_stop, signal) = ShutdownSignal::manual();

        rig.store
            .put("a-garbage", vec![0xff, 0xff, 0xff])
            .await
            .unwrap();
        rig.outbox.stash(FIRST, &event(1_000)).await.unwrap();

        let report = rig.outbox.drain_once(&signal).await;

        assert_eq!((report.delivered, report.failed, report.pending), (1, 0, 0));
        assert_eq!((report.dead_lettered, report.dead), (1, 1));
        assert_eq!(rig.store.ids().len(), 0);
        assert_eq!(rig.store.dead_ids(), ["a-garbage"]);
    }

    #[tokio::test]
    async fn three_garbage_entries_ahead_of_a_good_one_do_not_starve_it() {
        let rig = rig();
        let (_stop, signal) = ShutdownSignal::manual();

        for name in ["a-1", "a-2", "a-3"] {
            rig.store.put(name, vec![0xff, 0xff, 0xff]).await.unwrap();
        }

        rig.outbox.stash(FIRST, &event(1_000)).await.unwrap();

        let report = rig.outbox.drain_once(&signal).await;

        assert_eq!((report.delivered, report.dead_lettered), (1, 3));
        assert_eq!(rig.transport.published().len(), 1);
        assert_eq!(rig.store.ids().len(), 0);
    }

    #[tokio::test]
    async fn dead_lettered_entries_are_not_retried() {
        let rig = rig();
        let (_stop, signal) = ShutdownSignal::manual();

        rig.store.put("a-garbage", vec![0xff; 3]).await.unwrap();

        let first = rig.outbox.drain_once(&signal).await;
        let second = rig.outbox.drain_once(&signal).await;

        assert_eq!(first.dead_lettered, 1);
        assert_eq!(
            (second.dead_lettered, second.failed, second.pending),
            (0, 0, 0)
        );
        assert_eq!(second.dead, 1);
        assert_eq!(rig.store.dead_ids(), ["a-garbage"]);
    }

    #[tokio::test]
    async fn a_store_that_cannot_take_the_event_says_so() {
        let rig = rig();

        rig.store.fail_next_puts(1);

        assert!(rig.outbox.stash(FIRST, &event(1_000)).await.is_err());
        assert_eq!(rig.store.ids().len(), 0);
    }

    #[tokio::test]
    async fn leftovers_of_a_previous_run_are_delivered_at_startup() {
        let rig = rig();
        let (stop, signal) = ShutdownSignal::manual();

        rig.store
            .put(FIRST, event(900).encode_to_vec())
            .await
            .unwrap();

        let drain = rig.outbox.spawn_drain(signal);
        let store = rig.store.clone();

        eventually(move || store.ids().is_empty()).await;

        assert_eq!(rig.transport.published().len(), 1);

        stop.fire();
        drain.await.unwrap();
    }

    #[tokio::test]
    async fn the_drain_task_retries_with_backoff_until_the_stream_answers() {
        let rig = rig();
        let (stop, signal) = ShutdownSignal::manual();

        rig.transport.fail_next_acks(3, AckFailure::Refused);

        let drain = rig.outbox.spawn_drain(signal);

        rig.outbox.stash(FIRST, &event(1_000)).await.unwrap();

        let store = rig.store.clone();

        eventually(move || store.ids().is_empty()).await;

        assert_eq!(rig.transport.published().len(), 1);

        stop.fire();
        drain.await.unwrap();
    }

    #[tokio::test]
    async fn shutdown_stops_the_drain_and_keeps_what_is_pending() {
        let rig = rig();
        let (stop, signal) = ShutdownSignal::manual();

        rig.outbox.stash(FIRST, &event(1_000)).await.unwrap();
        rig.transport.fail_next_acks(1_000, AckFailure::Refused);

        let drain = rig.outbox.spawn_drain(signal);

        tokio::time::sleep(Duration::from_millis(30)).await;
        stop.fire();

        tokio::time::timeout(Duration::from_secs(5), drain)
            .await
            .expect("the drain task stops on shutdown")
            .unwrap();

        assert_eq!(rig.store.ids(), [FIRST]);
    }

    struct FailingOutboxStore {
        inner: Option<Arc<InMemoryOutboxStore>>,
    }

    impl OutboxStore for FailingOutboxStore {
        fn put<'life0, 'life1, 'async_trait>(
            &'life0 self,
            id: &'life1 str,
            payload: Vec<u8>,
        ) -> Pin<Box<dyn Future<Output = Result<(), MessagingError>> + Send + 'async_trait>>
        where
            'life0: 'async_trait,
            'life1: 'async_trait,
            Self: 'async_trait,
        {
            match &self.inner {
                Some(inner) => inner.put(id, payload),
                None => Box::pin(async { Err(MessagingError::JetStream("put failed".to_owned())) }),
            }
        }

        fn pending<'life0, 'async_trait>(
            &'life0 self,
            limit: usize,
        ) -> Pin<Box<dyn Future<Output = Result<OutboxPage, MessagingError>> + Send + 'async_trait>>
        where
            'life0: 'async_trait,
            Self: 'async_trait,
        {
            match &self.inner {
                Some(inner) => inner.pending(limit),
                None => {
                    Box::pin(async { Err(MessagingError::JetStream("pending failed".to_owned())) })
                }
            }
        }

        fn remove<'life0, 'life1, 'async_trait>(
            &'life0 self,
            id: &'life1 str,
        ) -> Pin<Box<dyn Future<Output = Result<(), MessagingError>> + Send + 'async_trait>>
        where
            'life0: 'async_trait,
            'life1: 'async_trait,
            Self: 'async_trait,
        {
            match &self.inner {
                Some(inner) => inner.remove(id),
                None => {
                    Box::pin(async { Err(MessagingError::JetStream("remove failed".to_owned())) })
                }
            }
        }

        fn quarantine<'life0, 'life1, 'async_trait>(
            &'life0 self,
            _id: &'life1 str,
        ) -> Pin<Box<dyn Future<Output = Result<(), MessagingError>> + Send + 'async_trait>>
        where
            'life0: 'async_trait,
            'life1: 'async_trait,
            Self: 'async_trait,
        {
            Box::pin(async { Err(MessagingError::JetStream("quarantine failed".to_owned())) })
        }
    }

    #[tokio::test]
    async fn stashing_a_dead_prefixed_or_malformed_event_id_is_refused() {
        let rig = rig();

        for bad_id in [
            "dead:anything",
            "dead:",
            "",
            ":leading",
            "trailing:",
            "has.dot",
            "has space",
        ] {
            let error = rig.outbox.stash(bad_id, &event(1_000)).await.unwrap_err();

            assert!(matches!(error, MessagingError::JetStream(_)), "{bad_id:?}");
        }

        assert_eq!(rig.store.ids().len(), 0);
    }

    #[tokio::test]
    async fn an_unreadable_outbox_reports_unreadable_and_is_not_healthy() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let outbox = AuditOutbox::new(
            Arc::new(FailingOutboxStore { inner: None }),
            Bus::new(Arc::new(InMemoryTransport::new())),
            Arc::new(|| 1_000),
            AuditOutboxPolicy::default(),
        );
        let (_stop, signal) = ShutdownSignal::manual();
        let report = outbox.drain_once(&signal).await;

        assert!(report.unreadable);
        assert!(!report.healthy());
        assert_eq!((report.delivered, report.failed, report.pending), (0, 0, 0));
    }

    #[tokio::test]
    async fn a_corrupted_entry_whose_quarantine_fails_stays_pending_for_retry() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let inner = Arc::new(InMemoryOutboxStore::new());

        inner
            .put("corrupted", vec![0xff, 0xff, 0xff])
            .await
            .unwrap();

        let outbox = AuditOutbox::new(
            Arc::new(FailingOutboxStore {
                inner: Some(inner.clone()),
            }),
            Bus::new(Arc::new(InMemoryTransport::new())),
            Arc::new(|| 1_000),
            AuditOutboxPolicy::default(),
        );
        let (_stop, signal) = ShutdownSignal::manual();
        let report = outbox.drain_once(&signal).await;

        assert_eq!(
            (report.dead_lettered, report.failed, report.pending),
            (0, 1, 1)
        );
        assert_eq!(inner.ids(), ["corrupted"]);
        assert_eq!(inner.dead_ids().len(), 0);
    }

    #[tokio::test]
    async fn drain_once_respects_batch_size_and_reports_remaining_pending() {
        let rig = rig_with(AuditOutboxPolicy {
            batch_size: 2,
            ..AuditOutboxPolicy::default()
        });
        let (_stop, signal) = ShutdownSignal::manual();

        for index in 0..5 {
            rig.outbox
                .stash(&format!("event-{index}:enrollment"), &event(1_000))
                .await
                .unwrap();
        }

        let first = rig.outbox.drain_once(&signal).await;
        let second = rig.outbox.drain_once(&signal).await;
        let third = rig.outbox.drain_once(&signal).await;

        assert_eq!((first.delivered, first.pending), (2, 3));
        assert_eq!((second.delivered, second.pending), (2, 1));
        assert_eq!((third.delivered, third.pending), (1, 0));
        assert_eq!(rig.store.ids().len(), 0);
    }

    #[tokio::test]
    async fn drain_once_stops_immediately_when_shutdown_has_already_fired() {
        let rig = rig();
        let (stop, signal) = ShutdownSignal::manual();

        rig.outbox.stash(FIRST, &event(1_000)).await.unwrap();
        stop.fire();

        let report = rig.outbox.drain_once(&signal).await;

        assert!(report.interrupted);
        assert_eq!((report.delivered, report.pending), (0, 1));
        assert_eq!(rig.store.ids(), [FIRST]);
        assert_eq!(rig.transport.published().len(), 0);
    }

    #[tokio::test]
    async fn oldest_age_clamps_future_event_timestamps_to_zero() {
        let rig = rig();
        let (_stop, signal) = ShutdownSignal::manual();

        rig.outbox.stash(FIRST, &event(2_000)).await.unwrap();
        rig.transport.fail_next_acks(1, AckFailure::Refused);

        let report = rig.outbox.drain_once(&signal).await;

        assert_eq!(report.pending, 1);
        assert_eq!(report.oldest_age_seconds, Some(0));
    }
}
