use crate::PaymentEngine;
use crate::ReconcilerConfig;
use crate::clock::Clock;
use crate::metrics::PaymentMetrics;
use facepay_platform::ShutdownSignal;
use facepay_store::PaymentStore;
use facepay_store::ReconcileItem;
use facepay_store::ReconcileWindow;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;

/// What one pass of the reconciler did.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ReconcileReport {
    /// Payments leased for a status query.
    pub claimed: usize,
    /// Payments the processor settled with an explicit answer.
    pub resolved: usize,
    /// Payments the processor did not settle; they keep their status and wait for the next
    /// attempt.
    pub unresolved: usize,
    /// Payments newly given up because their attempts or their age ran out.
    pub given_up: usize,
    /// The store could not be read or written; nothing was asked of the processor for the
    /// part that failed.
    pub store_failed: bool,
}

/// Totals since the service started, for the periodic summary line and for tests.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ReconcilerTotals {
    pub resolved: u64,
    pub unresolved: u64,
    pub given_up: u64,
}

#[derive(Debug, Default)]
struct Counters {
    resolved: AtomicU64,
    unresolved: AtomicU64,
    given_up: AtomicU64,
}

/// Finds payments left `pending`, `unknown` or `void_unknown` and settles them, but only
/// from an explicit processor answer to a **status query**.
///
/// Money safety rules:
///
/// - the only thing ever sent to the processor is a status query, through
///   [`PaymentEngine::resolve`]; a sale or a void is never sent from here, so a payment cannot be
///   charged or reversed twice by this component;
/// - the status moves only along transitions the state machine allows, by compare-and-set, and only
///   on an explicit `approved`, `declined` or `voided` answer; `not_found`, a timeout or anything
///   unclear leaves the payment as it is and counts an attempt;
/// - a payment is leased in the store before it is asked about, so overlapping passes and several
///   adapter instances never process one payment at the same time;
/// - when the attempts or the age run out the payment keeps its uncertain status and is reported
///   once at `error` level for an operator; no outcome is invented.
pub struct PaymentReconciler {
    engine: Arc<PaymentEngine>,
    store: Arc<dyn PaymentStore>,
    clock: Arc<dyn Clock>,
    config: ReconcilerConfig,
    counters: Counters,
    metrics: PaymentMetrics,
}

impl std::fmt::Debug for PaymentReconciler {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter
            .debug_struct("PaymentReconciler")
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

impl PaymentReconciler {
    pub fn new(
        engine: Arc<PaymentEngine>,
        store: Arc<dyn PaymentStore>,
        clock: Arc<dyn Clock>,
        config: ReconcilerConfig,
    ) -> Self {
        Self {
            engine,
            store,
            clock,
            config,
            counters: Counters::default(),
            metrics: PaymentMetrics::detached(),
        }
    }

    /// Counts resolved, unresolved and given-up payments into `metrics` as well.
    #[must_use]
    pub fn with_metrics(
        mut self,
        metrics: PaymentMetrics,
    ) -> Self {
        self.metrics = metrics;
        self
    }

    pub fn totals(&self) -> ReconcilerTotals {
        ReconcilerTotals {
            resolved: self.counters.resolved.load(Ordering::Relaxed),
            unresolved: self.counters.unresolved.load(Ordering::Relaxed),
            given_up: self.counters.given_up.load(Ordering::Relaxed),
        }
    }

    /// Runs passes until `shutdown`. A pass interrupted by the shutdown is safe to drop: the
    /// status query it was waiting for changes nothing at the processor, and the payment
    /// stays leased until the next attempt is due.
    #[tracing::instrument(skip_all, fields(
        interval_secs = self.config.interval_secs,
        grace_secs = self.config.grace_secs,
        max_attempts = self.config.max_attempts,
    ))]
    pub async fn run(
        &self,
        shutdown: ShutdownSignal,
    ) {
        tracing::info!("payment reconciler started");

        loop {
            tokio::select! {
                () = shutdown.clone().wait() => break,
                () = tokio::time::sleep(self.config.interval()) => {}
            }

            tokio::select! {
                () = shutdown.clone().wait() => break,
                _ = self.tick() => {}
            }
        }

        tracing::info!("payment reconciler stopped");
    }

    /// One pass: report the payments whose attempts or age ran out, then ask the processor
    /// about those that are due.
    #[tracing::instrument(skip_all, fields(
        claimed = tracing::field::Empty,
        resolved = tracing::field::Empty,
        unresolved = tracing::field::Empty,
        given_up = tracing::field::Empty,
    ))]
    pub async fn tick(&self) -> ReconcileReport {
        let window = self.window();
        let mut report = ReconcileReport::default();

        match self.store.give_up_unresolved(&window).await {
            Ok(items) => {
                report.given_up = items.len();

                for item in &items {
                    Self::report_given_up(item, &window);
                }
            }
            Err(error) => {
                report.store_failed = true;

                tracing::error!(%error, "payments that ran out of attempts could not be checked");
            }
        }

        match self.store.claim_unresolved(&window).await {
            Ok(items) => {
                report.claimed = items.len();

                for item in items {
                    if self.reconcile(item).await {
                        report.resolved += 1;
                    } else {
                        report.unresolved += 1;
                    }
                }
            }
            Err(error) => {
                report.store_failed = true;

                tracing::error!(%error, "unresolved payments could not be claimed");
            }
        }

        self.record(&report);

        report
    }

    fn window(&self) -> ReconcileWindow {
        let seconds = |value: u64| i64::try_from(value).unwrap_or(i64::MAX);

        ReconcileWindow {
            now_unix: self.clock.now_unix(),
            grace_secs: seconds(self.config.grace_secs),
            retry_after_secs: seconds(self.config.retry_after_secs),
            max_attempts: self.config.max_attempts,
            max_age_secs: seconds(self.config.max_age_secs),
            limit: self.config.batch_size,
        }
    }

    fn report_given_up(
        item: &ReconcileItem,
        window: &ReconcileWindow,
    ) {
        tracing::error!(
            payment_id = %item.record.id,
            status = item.record.status.as_str(),
            attempts = item.attempts,
            age_secs = window.now_unix.saturating_sub(item.record.created_at_unix),
            "payment is still not settled and is no longer retried; it needs an operator \
             (the processor's reconciliation file or a manual check)"
        );
    }

    /// Asks the processor about one leased payment. `true` when the processor settled it.
    #[tracing::instrument(skip_all, fields(
        payment_id = %item.record.id,
        status = item.record.status.as_str(),
        attempt = item.attempts,
    ))]
    async fn reconcile(
        &self,
        item: ReconcileItem,
    ) -> bool {
        let from = item.record.status;
        let after = self.engine.resolve(item.record).await;

        if after.status.is_unresolved() {
            tracing::warn!(
                status = after.status.as_str(),
                attempt = item.attempts,
                "processor did not settle the payment; it stays as it is"
            );

            false
        } else {
            tracing::info!(
                from = from.as_str(),
                to = after.status.as_str(),
                "payment settled by the processor's answer"
            );

            true
        }
    }

    fn record(
        &self,
        report: &ReconcileReport,
    ) {
        let add = |counter: &AtomicU64, value: usize| {
            counter.fetch_add(u64::try_from(value).unwrap_or(u64::MAX), Ordering::Relaxed);
        };

        add(&self.counters.resolved, report.resolved);
        add(&self.counters.unresolved, report.unresolved);
        add(&self.counters.given_up, report.given_up);
        self.metrics
            .reconciled(report.resolved, report.unresolved, report.given_up);

        let span = tracing::Span::current();

        span.record("claimed", report.claimed);
        span.record("resolved", report.resolved);
        span.record("unresolved", report.unresolved);
        span.record("given_up", report.given_up);

        if report.claimed > 0 || report.given_up > 0 {
            let totals = self.totals();

            tracing::info!(
                claimed = report.claimed,
                resolved = report.resolved,
                unresolved = report.unresolved,
                given_up = report.given_up,
                given_up_total = totals.given_up,
                "reconciler pass finished"
            );
        }
    }
}
