use crate::latency_window::LatencyWindow;
use crate::latency_window::WindowSummary;
use crate::metrics::GateMetrics;
use facepay_platform::metrics::Gauge;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;
use std::time::Duration;
use std::time::Instant;
use tokio::sync::Mutex;
use tokio::sync::OwnedSemaphorePermit;
use tokio::sync::Semaphore;
use tokio::sync::TryAcquireError;

/// The limit of an engine nobody configured: high enough never to hold anything back, so a
/// worker built without gate settings behaves as it did before the gate existed.
const UNCONFIGURED_LIMIT: usize = 4096;
const UNCONFIGURED_TIMEOUT: Duration = Duration::from_secs(1);
const DIRECTION_UP: &str = "up";
const DIRECTION_DOWN: &str = "down";
const REFUSAL_FULL: &str = "full";
const REFUSAL_TIMEOUT: &str = "timeout";
const REFUSAL_CLOSED: &str = "closed";

/// Why a model run was not admitted. Every one of them is a refusal; none can be read as a pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GateRefusal {
    /// The slots are busy and the waiting line is full.
    Full,
    /// The request waited the whole queue timeout without getting a slot.
    TimedOut,
    /// The gate was shut down.
    Closed,
}

/// Lets at most `limit` compute-heavy model runs go at once, with a bounded waiting line in
/// front of them. The limit can be moved while the gate is in use: the semaphore holds
/// `max_limit` permits, and lowering the limit makes the gate keep ("park") the extra ones.
/// A run that holds a permit is never interrupted; a permit that is busy is taken when it is
/// released.
#[derive(Debug)]
pub(crate) struct InferenceGate {
    slots: Arc<Semaphore>,
    parked: Mutex<Vec<OwnedSemaphorePermit>>,
    limit: AtomicUsize,
    min_limit: usize,
    max_limit: usize,
    waiting: AtomicUsize,
    peak_demand: AtomicUsize,
    max_waiting: usize,
    timeout: Duration,
    timeouts: AtomicU64,
    saturated: AtomicBool,
    latencies: Arc<LatencyWindow>,
    metrics: GateMetrics,
}

/// A slot for one model run. Dropping it releases the slot and records how long the run took;
/// a run that panicked releases the slot too (the permit is dropped while unwinding) but its
/// time says nothing about the machine and is not recorded.
#[derive(Debug)]
pub(crate) struct InferencePermit {
    _permit: OwnedSemaphorePermit,
    started: Instant,
    window: Arc<LatencyWindow>,
    in_flight: Gauge,
}

/// Counts one request as waiting for as long as it lives.
struct Waiting<'a>(&'a AtomicUsize, &'a Gauge);

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
        self.1.dec();
    }
}

impl Drop for InferencePermit {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            self.window.record(self.started.elapsed());
        }

        self.in_flight.dec();
    }
}

impl InferenceGate {
    /// A gate that starts at `initial` slots and can be moved within `min..=max`; up to
    /// `max_waiting` requests wait, each for at most `timeout`.
    pub(crate) fn new(
        initial: usize,
        min: usize,
        max: usize,
        max_waiting: usize,
        timeout: Duration,
    ) -> Self {
        let max_limit = max.max(1);
        let min_limit = min.clamp(1, max_limit);
        let initial = initial.clamp(min_limit, max_limit);
        let slots = Arc::new(Semaphore::new(max_limit));
        let mut parked = Vec::with_capacity(max_limit - initial);

        for _ in initial..max_limit {
            // A fresh semaphore has every permit free, so this cannot fail.
            if let Ok(permit) = Arc::clone(&slots).try_acquire_owned() {
                parked.push(permit);
            }
        }

        Self {
            slots,
            parked: Mutex::new(parked),
            limit: AtomicUsize::new(initial),
            min_limit,
            max_limit,
            waiting: AtomicUsize::new(0),
            peak_demand: AtomicUsize::new(0),
            max_waiting,
            timeout,
            timeouts: AtomicU64::new(0),
            saturated: AtomicBool::new(false),
            latencies: Arc::new(LatencyWindow::new()),
            metrics: GateMetrics::new(&facepay_platform::MetricsRegistry::new()),
        }
    }

    /// A gate that holds nothing back, for an engine that was not given settings.
    pub(crate) fn unconfigured() -> Self {
        Self::new(
            UNCONFIGURED_LIMIT,
            1,
            UNCONFIGURED_LIMIT,
            UNCONFIGURED_LIMIT,
            UNCONFIGURED_TIMEOUT,
        )
    }

    /// Reports into `metrics`.
    #[must_use]
    pub(crate) fn with_metrics(
        mut self,
        metrics: GateMetrics,
    ) -> Self {
        metrics.limit().set_count(self.limit());
        self.metrics = metrics;

        self
    }

    /// Takes a slot: at once when one is free, otherwise after waiting in line. The slot is
    /// released when the permit is dropped.
    #[tracing::instrument(skip_all, fields(limit = self.limit(), max_waiting = self.max_waiting))]
    pub(crate) async fn admit(&self) -> Result<InferencePermit, GateRefusal> {
        match Arc::clone(&self.slots).try_acquire_owned() {
            Ok(permit) => {
                self.saturated.store(false, Ordering::Relaxed);

                return Ok(self.permit(permit));
            }
            Err(TryAcquireError::Closed) => return Err(GateRefusal::Closed),
            Err(TryAcquireError::NoPermits) => {}
        }

        let queued = Instant::now();
        let place = self.waiting.fetch_add(1, Ordering::SeqCst);

        self.peak_demand.fetch_max(place + 1, Ordering::SeqCst);
        self.metrics.queue_depth().inc();

        let _waiting = Waiting(&self.waiting, self.metrics.queue_depth());

        if place >= self.max_waiting {
            return Err(self.refused(GateRefusal::Full));
        }

        match tokio::time::timeout(self.timeout, Arc::clone(&self.slots).acquire_owned()).await {
            Ok(Ok(permit)) => {
                self.metrics.wait().observe(queued.elapsed());

                Ok(self.permit(permit))
            }
            Ok(Err(_)) => Err(GateRefusal::Closed),
            Err(_) => Err(self.refused(GateRefusal::TimedOut)),
        }
    }

    /// The number of model runs allowed at once now.
    pub(crate) fn limit(&self) -> usize {
        self.limit.load(Ordering::SeqCst)
    }

    /// Requests waiting for a slot now.
    #[cfg(test)]
    pub(crate) fn queue_depth(&self) -> usize {
        self.waiting.load(Ordering::SeqCst)
    }

    /// Requests that waited the whole timeout, since the gate was built.
    pub(crate) fn timeouts(&self) -> u64 {
        self.timeouts.load(Ordering::SeqCst)
    }

    /// The largest number of requests that wanted to wait since the last call, counting those
    /// turned away because the line was full: it is the demand the slots could not serve.
    pub(crate) fn take_peak_demand(&self) -> usize {
        self.peak_demand
            .swap(self.waiting.load(Ordering::SeqCst), Ordering::SeqCst)
    }

    #[cfg(test)]
    pub(crate) fn record_latency(
        &self,
        elapsed: Duration,
    ) {
        self.latencies.record(elapsed);
    }

    /// The durations of the model runs finished since the last call.
    pub(crate) fn drain_latencies(&self) -> WindowSummary {
        self.latencies.drain()
    }

    /// Moves the limit to `wanted`, kept within the bounds of the gate, and returns the limit
    /// that holds afterwards. Lowering waits for busy slots to be released, so it can take as
    /// long as the runs in progress; it never interrupts one. Dropping the future part-way
    /// leaves the limit where it had got to.
    #[tracing::instrument(skip_all, fields(wanted = wanted))]
    pub(crate) async fn set_limit(
        &self,
        wanted: usize,
    ) -> usize {
        let target = wanted.clamp(self.min_limit, self.max_limit);
        let wanted_parked = self.max_limit - target;
        let mut parked = self.parked.lock().await;
        let from = self.limit();

        while parked.len() > wanted_parked {
            drop(parked.pop());
            self.limit.fetch_add(1, Ordering::SeqCst);
        }

        while parked.len() < wanted_parked {
            let Ok(permit) = Arc::clone(&self.slots).acquire_owned().await else {
                break;
            };

            parked.push(permit);
            self.limit.fetch_sub(1, Ordering::SeqCst);
        }

        let to = self.limit();

        self.metrics.limit().set_count(to);

        if to != from {
            self.metrics.limit_changed(if to > from {
                DIRECTION_UP
            } else {
                DIRECTION_DOWN
            });
            tracing::info!(from, to, "inference limit changed");
        }

        to
    }

    fn permit(
        &self,
        permit: OwnedSemaphorePermit,
    ) -> InferencePermit {
        self.metrics.in_flight().inc();

        InferencePermit {
            _permit: permit,
            started: Instant::now(),
            window: Arc::clone(&self.latencies),
            in_flight: self.metrics.in_flight().clone(),
        }
    }

    /// Counts a refusal and says so once per episode of overload, not once per request: a flood
    /// would turn the log into noise.
    fn refused(
        &self,
        refusal: GateRefusal,
    ) -> GateRefusal {
        let reason = match refusal {
            GateRefusal::Full => REFUSAL_FULL,
            GateRefusal::TimedOut => REFUSAL_TIMEOUT,
            GateRefusal::Closed => REFUSAL_CLOSED,
        };

        if refusal == GateRefusal::TimedOut {
            self.timeouts.fetch_add(1, Ordering::SeqCst);
        }

        self.metrics.refused(reason);

        if !self.saturated.swap(true, Ordering::Relaxed) {
            tracing::warn!(
                reason,
                limit = self.limit(),
                max_waiting = self.max_waiting,
                timeout_ms = u64::try_from(self.timeout.as_millis()).unwrap_or(u64::MAX),
                "inference gate is saturated; requests are refused until a slot is free again"
            );
        }

        refusal
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use facepay_platform::MetricsRegistry;
    use facepay_platform::testing::TestLogging;

    fn gate(
        initial: usize,
        max: usize,
        max_waiting: usize,
        timeout: Duration,
    ) -> Arc<InferenceGate> {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        Arc::new(InferenceGate::new(initial, 1, max, max_waiting, timeout))
    }

    async fn settle() {
        for _ in 0..8 {
            tokio::task::yield_now().await;
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_free_slot_is_taken_without_waiting() {
        let gate = gate(1, 1, 0, Duration::from_millis(10));

        assert!(gate.admit().await.is_ok());
        assert_eq!(gate.queue_depth(), 0);
    }

    #[tokio::test(start_paused = true)]
    async fn busy_slots_and_a_full_line_refuse_at_once() {
        let gate = gate(1, 1, 1, Duration::from_secs(30));
        let held = gate.admit().await.unwrap();
        let waiter = {
            let gate = Arc::clone(&gate);

            tokio::spawn(async move { gate.admit().await.map(drop) })
        };

        settle().await;

        assert_eq!(gate.queue_depth(), 1);
        assert_eq!(gate.admit().await.map(drop), Err(GateRefusal::Full));

        drop(held);

        assert_eq!(
            waiter.await.unwrap(),
            Ok(()),
            "the waiting request is served"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_request_that_waits_too_long_is_refused_and_leaves_the_line() {
        let gate = gate(1, 1, 4, Duration::from_millis(50));
        let _held = gate.admit().await.unwrap();
        let waiter = {
            let gate = Arc::clone(&gate);

            tokio::spawn(async move { gate.admit().await.map(drop) })
        };

        settle().await;
        tokio::time::advance(Duration::from_millis(60)).await;

        assert_eq!(waiter.await.unwrap(), Err(GateRefusal::TimedOut));
        assert_eq!(gate.queue_depth(), 0);
        assert_eq!(gate.timeouts(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn lowering_the_limit_leaves_running_work_alone_and_holds_new_work_back() {
        let gate = gate(3, 3, 0, Duration::from_millis(10));
        let first = gate.admit().await.unwrap();
        let second = gate.admit().await.unwrap();
        let third = gate.admit().await.unwrap();
        let lowering = {
            let gate = Arc::clone(&gate);

            tokio::spawn(async move { gate.set_limit(1).await })
        };

        settle().await;

        assert!(
            !lowering.is_finished(),
            "waits for busy slots to be released"
        );
        assert_eq!(gate.admit().await.map(drop), Err(GateRefusal::Full));

        drop(first);
        drop(second);

        assert_eq!(lowering.await.unwrap(), 1);
        assert_eq!(gate.limit(), 1);
        assert_eq!(
            gate.admit().await.map(drop),
            Err(GateRefusal::Full),
            "the third run still holds the only slot"
        );

        drop(third);

        assert!(gate.admit().await.is_ok());
    }

    #[tokio::test(start_paused = true)]
    async fn raising_the_limit_lets_the_waiting_through_at_once() {
        let gate = gate(1, 3, 4, Duration::from_secs(30));
        let _held = gate.admit().await.unwrap();
        let waiters: Vec<_> = (0..2)
            .map(|_| {
                let gate = Arc::clone(&gate);

                tokio::spawn(async move { gate.admit().await })
            })
            .collect();

        settle().await;

        assert_eq!(gate.queue_depth(), 2);
        assert_eq!(gate.set_limit(3).await, 3);

        for waiter in waiters {
            assert!(waiter.await.unwrap().is_ok());
        }
    }

    #[tokio::test(start_paused = true)]
    async fn the_limit_stays_within_its_bounds() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let gate = InferenceGate::new(2, 2, 5, 0, Duration::from_millis(10));

        assert_eq!(gate.set_limit(100).await, 5);
        assert_eq!(gate.set_limit(0).await, 2);
        assert_eq!(gate.limit(), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn an_initial_limit_outside_the_bounds_is_clamped() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        assert_eq!(
            InferenceGate::new(50, 1, 4, 0, Duration::from_millis(10)).limit(),
            4
        );
        assert_eq!(
            InferenceGate::new(0, 2, 4, 0, Duration::from_millis(10)).limit(),
            2
        );
    }

    #[tokio::test]
    async fn a_panicking_run_gives_its_slot_back() {
        let gate = gate(1, 1, 0, Duration::from_millis(10));
        let permit = gate.admit().await.unwrap();
        let outcome = tokio::task::spawn_blocking(move || {
            let _permit = permit;

            panic!("the model fell over");
        })
        .await;

        assert!(outcome.is_err());
        assert!(gate.admit().await.is_ok(), "the slot is free again");
        assert_eq!(
            gate.drain_latencies().samples,
            1,
            "only the run that finished is recorded, not the panic"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn finished_runs_feed_the_latency_window() {
        let gate = gate(2, 2, 0, Duration::from_millis(10));

        drop(gate.admit().await.unwrap());
        drop(gate.admit().await.unwrap());

        let summary = gate.drain_latencies();

        assert_eq!(summary.samples, 2);
        assert!(summary.p90.is_some());
        assert_eq!(gate.drain_latencies().samples, 0);
    }

    #[tokio::test(start_paused = true)]
    async fn refusals_changes_and_slots_are_counted_in_the_metrics() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let metrics = GateMetrics::new(&MetricsRegistry::new());
        let gate =
            InferenceGate::new(1, 1, 2, 0, Duration::from_millis(10)).with_metrics(metrics.clone());
        let held = gate.admit().await.unwrap();

        assert_eq!(metrics.in_flight().get(), 1);
        assert_eq!(gate.admit().await.map(drop), Err(GateRefusal::Full));
        assert_eq!(metrics.refusals("full"), 1);
        assert_eq!(gate.set_limit(1).await, 1);
        assert_eq!(
            metrics.limit_changes("up") + metrics.limit_changes("down"),
            0
        );

        drop(held);

        assert_eq!(metrics.in_flight().get(), 0);
        assert_eq!(gate.set_limit(2).await, 2);
        assert_eq!(metrics.limit().get(), 2);
        assert_eq!(metrics.limit_changes("up"), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn demand_counts_requests_turned_away_and_resets_when_read() {
        let gate = gate(1, 1, 0, Duration::from_millis(10));
        let _held = gate.admit().await.unwrap();

        assert_eq!(gate.admit().await.map(drop), Err(GateRefusal::Full));
        assert_eq!(gate.take_peak_demand(), 1);
        assert_eq!(gate.take_peak_demand(), 0);
    }

    #[tokio::test]
    async fn panicking_run_clears_in_flight_and_leaves_latency_window_empty() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let metrics = GateMetrics::new(&MetricsRegistry::new());
        let gate = Arc::new(
            InferenceGate::new(1, 1, 1, 0, Duration::from_millis(10)).with_metrics(metrics.clone()),
        );
        let permit = gate.admit().await.unwrap();

        assert_eq!(metrics.in_flight().get(), 1);

        let outcome = tokio::task::spawn_blocking(move || {
            let _permit = permit;

            panic!("model panicked");
        })
        .await;

        assert!(outcome.is_err());
        assert_eq!(metrics.in_flight().get(), 0);
        assert_eq!(
            gate.drain_latencies().samples,
            0,
            "panicked run must not pollute latency window"
        );
        assert!(gate.admit().await.is_ok());
    }

    #[tokio::test(start_paused = true)]
    async fn aborting_a_pending_limit_decrease_keeps_limit_and_permits_consistent() {
        let gate = gate(3, 3, 0, Duration::from_millis(10));
        let first = gate.admit().await.unwrap();
        let second = gate.admit().await.unwrap();
        let third = gate.admit().await.unwrap();
        let lowering = {
            let gate = Arc::clone(&gate);

            tokio::spawn(async move { gate.set_limit(1).await })
        };

        settle().await;
        drop(first);
        settle().await;

        lowering.abort();
        let _ = lowering.await;

        assert_eq!(gate.limit(), 2);

        drop(second);
        drop(third);

        assert_eq!(gate.set_limit(3).await, 3);

        let _a = gate.admit().await.unwrap();
        let _b = gate.admit().await.unwrap();
        let _c = gate.admit().await.unwrap();

        assert_eq!(gate.admit().await.map(drop), Err(GateRefusal::Full));
    }

    #[tokio::test(start_paused = true)]
    async fn dynamic_decrease_and_increase_under_load_clamps_to_bounds() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let metrics = GateMetrics::new(&MetricsRegistry::new());
        let gate = Arc::new(
            InferenceGate::new(4, 2, 4, 4, Duration::from_secs(30)).with_metrics(metrics.clone()),
        );
        let p1 = gate.admit().await.unwrap();
        let p2 = gate.admit().await.unwrap();
        let p3 = gate.admit().await.unwrap();
        let lowering = {
            let gate = Arc::clone(&gate);

            tokio::spawn(async move { gate.set_limit(1).await })
        };

        settle().await;
        assert!(!lowering.is_finished());

        drop(p1);

        assert_eq!(lowering.await.unwrap(), 2, "clamped to min_limit");
        assert_eq!(metrics.limit_changes("down"), 1);

        let waiter = {
            let gate = Arc::clone(&gate);

            tokio::spawn(async move { gate.admit().await })
        };

        settle().await;
        assert_eq!(gate.queue_depth(), 1);
        assert_eq!(gate.set_limit(99).await, 4, "clamped to max_limit");
        assert_eq!(metrics.limit_changes("up"), 1);
        assert!(waiter.await.unwrap().is_ok());

        drop(p2);
        drop(p3);
    }

    #[tokio::test(start_paused = true)]
    async fn zero_max_and_inverted_bounds_are_clamped_safely() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let zero_max = InferenceGate::new(0, 0, 0, 0, Duration::from_millis(10));

        assert_eq!(zero_max.limit(), 1);
        assert!(zero_max.admit().await.is_ok());

        let inverted = InferenceGate::new(5, 10, 3, 0, Duration::from_millis(10));

        assert_eq!(inverted.limit(), 3);
        assert_eq!(inverted.set_limit(1).await, 3);
        assert_eq!(inverted.set_limit(99).await, 3);
    }
}
