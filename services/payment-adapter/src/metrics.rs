//! What the payment adapter reports to Prometheus: status transitions, payments stuck in an
//! uncertain status, the reconciler's results and processor latency. Amounts, currencies,
//! payment ids, references and users are never labels.

use crate::PaymentProcessor;
use crate::SaleOrder;
use crate::SaleVerdict;
use crate::StatusQuery;
use crate::StatusVerdict;
use crate::VoidOrder;
use crate::VoidVerdict;
use crate::clock::Clock;
use async_trait::async_trait;
use facepay_platform::MetricsRegistry;
use facepay_platform::ShutdownSignal;
use facepay_platform::metrics::Counter;
use facepay_platform::metrics::CounterVec;
use facepay_platform::metrics::GaugeVec;
use facepay_platform::metrics::LatencyHistogramVec;
use facepay_store::PaymentStatus;
use facepay_store::PaymentStore;
use facepay_store::StoreError;
use facepay_store::StuckPayments;
use std::sync::Arc;
use std::time::Duration;
use std::time::Instant;

/// How often the stuck-payment gauges are refreshed.
const STUCK_CHECK_INTERVAL: Duration = Duration::from_secs(60);

/// The payment adapter's metrics. Cloning shares the series.
#[derive(Debug, Clone)]
pub struct PaymentMetrics {
    transitions: CounterVec<2>,
    stuck: GaugeVec<1>,
    stuck_check_failures: Counter,
    reconciled: CounterVec<1>,
    processor: LatencyHistogramVec<2>,
}

/// A [`PaymentProcessor`] that times every call and counts its verdict, then passes the
/// verdict on unchanged.
#[derive(Debug)]
pub struct MeteredProcessor {
    inner: Arc<dyn PaymentProcessor>,
    metrics: PaymentMetrics,
}

/// Refreshes the stuck-payment gauges: payments in `pending`, `unknown` or `void_unknown`
/// whose status has not changed for longer than the reconciler's grace period. Runs whether
/// the reconciler is on or off, because stuck payments need an operator either way.
pub struct StuckPaymentMonitor {
    store: Arc<dyn PaymentStore>,
    clock: Arc<dyn Clock>,
    metrics: PaymentMetrics,
    grace_secs: i64,
}

impl PaymentMetrics {
    pub fn new(registry: &MetricsRegistry) -> Self {
        Self {
            transitions: registry.counter_vec(
                "payment_transitions",
                "Stored payment status changes, from one status to another (`none` for a new sale)",
                ["from", "to"],
            ),
            stuck: registry.gauge_vec(
                "payments_stuck",
                "Payments unchanged in an uncertain status for longer than the reconciler grace",
                ["status"],
            ),
            stuck_check_failures: registry.counter(
                "payments_stuck_check_failures",
                "Times the stuck-payment count could not be read from the store",
            ),
            reconciled: registry.counter_vec(
                "payment_reconciler_results",
                "Payments the reconciler resolved, left unresolved or gave up on",
                ["result"],
            ),
            processor: registry.latency_vec(
                "payment_processor_duration_seconds",
                "Time the processor took to answer, by operation and verdict",
                ["operation", "verdict"],
            ),
        }
    }

    /// Metrics nobody scrapes, for components built without a registry.
    pub(crate) fn detached() -> Self {
        Self::new(&MetricsRegistry::new())
    }

    pub(crate) fn admitted(&self) {
        self.transitions
            .inc(["none", PaymentStatus::Pending.as_str()]);
    }

    pub(crate) fn transitioned(
        &self,
        from: PaymentStatus,
        to: PaymentStatus,
    ) {
        self.transitions.inc([from.as_str(), to.as_str()]);
    }

    pub(crate) fn reconciled(
        &self,
        resolved: usize,
        unresolved: usize,
        given_up: usize,
    ) {
        let amount = |value: usize| u64::try_from(value).unwrap_or(u64::MAX);

        self.reconciled.inc_by(["resolved"], amount(resolved));
        self.reconciled.inc_by(["unresolved"], amount(unresolved));
        self.reconciled.inc_by(["given_up"], amount(given_up));
    }

    fn stuck(
        &self,
        stuck: StuckPayments,
    ) {
        let value = |count: u64| i64::try_from(count).unwrap_or(i64::MAX);

        self.stuck.set(["pending"], value(stuck.pending));
        self.stuck.set(["unknown"], value(stuck.unknown));
        self.stuck.set(["void_unknown"], value(stuck.void_unknown));
    }

    fn processed(
        &self,
        operation: &'static str,
        verdict: &'static str,
        elapsed: Duration,
    ) {
        self.processor.observe([operation, verdict], elapsed);
    }

    pub fn transitions(
        &self,
        from: &'static str,
        to: &'static str,
    ) -> u64 {
        self.transitions.get([from, to])
    }

    pub fn stuck_count(
        &self,
        status: &'static str,
    ) -> i64 {
        self.stuck.get([status])
    }

    pub fn reconciler_results(
        &self,
        result: &'static str,
    ) -> u64 {
        self.reconciled.get([result])
    }
}

impl MeteredProcessor {
    pub fn new(
        inner: Arc<dyn PaymentProcessor>,
        metrics: PaymentMetrics,
    ) -> Self {
        Self { inner, metrics }
    }
}

#[async_trait]
impl PaymentProcessor for MeteredProcessor {
    async fn sale(
        &self,
        order: &SaleOrder,
    ) -> SaleVerdict {
        let started = Instant::now();
        let verdict = self.inner.sale(order).await;
        let label = match &verdict {
            SaleVerdict::Approved { .. } => "approved",
            SaleVerdict::Declined { .. } => "declined",
            SaleVerdict::Unavailable => "unavailable",
            SaleVerdict::Unknown => "unknown",
        };

        self.metrics.processed("sale", label, started.elapsed());

        verdict
    }

    async fn void(
        &self,
        order: &VoidOrder,
    ) -> VoidVerdict {
        let started = Instant::now();
        let verdict = self.inner.void(order).await;
        let label = match verdict {
            VoidVerdict::Voided => "voided",
            VoidVerdict::Refused => "refused",
            VoidVerdict::Unknown => "unknown",
        };

        self.metrics.processed("void", label, started.elapsed());

        verdict
    }

    async fn status(
        &self,
        query: &StatusQuery,
    ) -> StatusVerdict {
        let started = Instant::now();
        let verdict = self.inner.status(query).await;
        let label = match &verdict {
            StatusVerdict::Approved { .. } => "approved",
            StatusVerdict::Declined { .. } => "declined",
            StatusVerdict::Voided => "voided",
            StatusVerdict::NotFound => "not_found",
            StatusVerdict::Unknown => "unknown",
        };

        self.metrics.processed("status", label, started.elapsed());

        verdict
    }
}

impl std::fmt::Debug for StuckPaymentMonitor {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter
            .debug_struct("StuckPaymentMonitor")
            .field("grace_secs", &self.grace_secs)
            .finish_non_exhaustive()
    }
}

impl StuckPaymentMonitor {
    pub fn new(
        store: Arc<dyn PaymentStore>,
        clock: Arc<dyn Clock>,
        metrics: PaymentMetrics,
        grace_secs: u64,
    ) -> Self {
        Self {
            store,
            clock,
            metrics,
            grace_secs: i64::try_from(grace_secs).unwrap_or(i64::MAX),
        }
    }

    /// Refreshes the gauges once a minute until `shutdown`.
    #[tracing::instrument(skip_all, fields(grace_secs = self.grace_secs))]
    pub async fn run(
        &self,
        shutdown: ShutdownSignal,
    ) {
        loop {
            let _ = self.check().await;

            tokio::select! {
                () = shutdown.clone().wait() => break,
                () = tokio::time::sleep(STUCK_CHECK_INTERVAL) => {}
            }
        }
    }

    /// Counts the stuck payments and sets the gauges. A store failure leaves the gauges as
    /// they were and is counted and logged; it is never read as "nothing is stuck".
    #[tracing::instrument(skip_all)]
    pub async fn check(&self) -> Result<StuckPayments, StoreError> {
        let since = self.clock.now_unix().saturating_sub(self.grace_secs);

        match self.store.count_stuck(since).await {
            Ok(stuck) => {
                self.metrics.stuck(stuck);

                if stuck != StuckPayments::default() {
                    tracing::warn!(
                        pending = stuck.pending,
                        unknown = stuck.unknown,
                        void_unknown = stuck.void_unknown,
                        "payments are stuck in an uncertain status"
                    );
                }

                Ok(stuck)
            }
            Err(error) => {
                self.metrics.stuck_check_failures.inc();
                tracing::error!(%error, "stuck payments could not be counted");

                Err(error)
            }
        }
    }
}
