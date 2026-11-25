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

const DEFAULT_INITIAL_BACKOFF: Duration = Duration::from_secs(1);
const DEFAULT_MAX_BACKOFF: Duration = Duration::from_secs(300);
const DEFAULT_IDLE_INTERVAL: Duration = Duration::from_secs(300);
const DEFAULT_BATCH_SIZE: usize = 256;
const MAX_BACKOFF_EXPONENT: u32 = 24;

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
            initial_backoff: DEFAULT_INITIAL_BACKOFF,
            max_backoff: DEFAULT_MAX_BACKOFF,
            idle_interval: DEFAULT_IDLE_INTERVAL,
            batch_size: DEFAULT_BATCH_SIZE,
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
        let factor = 2_u32.saturating_pow(self.failures.min(MAX_BACKOFF_EXPONENT));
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
#[path = "audit_outbox_tests.rs"]
mod tests;
