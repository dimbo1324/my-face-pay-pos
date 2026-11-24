//! Prometheus metrics behind a small typed facade.
//!
//! A service builds its own metrics struct from a [`MetricsRegistry`] once and records
//! through its methods; nothing outside this module names a metric by string at the call
//! site. Label values are `&'static str` by construction, so a label can only carry one of
//! the values written in the code: a user id, a terminal fingerprint, an amount or an
//! address cannot become a label, and the cardinality of every family is bounded.
//!
//! The registry is served in the `OpenMetrics` text format, which Prometheus scrapes
//! natively, on the internal health listener at `GET /metrics`; it is never mounted on a
//! terminal or bank listener.

use prometheus_client::encoding::text::encode;
use prometheus_client::metrics::counter::Counter as RawCounter;
use prometheus_client::metrics::family::Family;
use prometheus_client::metrics::gauge::Gauge as RawGauge;
use prometheus_client::metrics::histogram::Histogram as RawHistogram;
use prometheus_client::registry::Metric;
use prometheus_client::registry::Registry;
use std::any::Any;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::MutexGuard;
use std::sync::PoisonError;
use std::time::Duration;

/// The `Content-Type` of a rendered registry.
pub const METRICS_CONTENT_TYPE: &str = "application/openmetrics-text; version=1.0.0; charset=utf-8";

const PREFIX: &str = "facepay";

/// Upper bounds of the latency buckets, in seconds: from a cache hit to the longest bank
/// timeout the gateway allows (130 s).
const LATENCY_BUCKETS_SECONDS: [f64; 15] = [
    0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0, 10.0, 20.0, 30.0, 60.0, 130.0,
];

type LabelSet<const N: usize> = [(&'static str, &'static str); N];

type HistogramFamily<const N: usize> = Family<LabelSet<N>, RawHistogram, fn() -> RawHistogram>;

/// The metrics of one process. Cloning shares the registry. Asking twice for the same name
/// and kind returns the same metric, so components built more than once share their series.
#[derive(Clone)]
pub struct MetricsRegistry {
    inner: Arc<Mutex<RegistryState>>,
}

struct RegistryState {
    registry: Registry,
    handles: HashMap<&'static str, Box<dyn Any + Send>>,
}

/// A monotonic count without labels.
#[derive(Debug, Clone, Default)]
pub struct Counter {
    inner: RawCounter,
}

/// Counters split by `N` labels with values from the code.
#[derive(Debug, Clone)]
pub struct CounterVec<const N: usize> {
    names: [&'static str; N],
    family: Family<LabelSet<N>, RawCounter>,
}

/// A value that goes up and down, without labels.
#[derive(Debug, Clone, Default)]
pub struct Gauge {
    inner: RawGauge,
}

/// Gauges split by `N` labels with values from the code.
#[derive(Debug, Clone)]
pub struct GaugeVec<const N: usize> {
    names: [&'static str; N],
    family: Family<LabelSet<N>, RawGauge>,
}

/// A distribution of durations in seconds, without labels.
#[derive(Debug, Clone)]
pub struct LatencyHistogram {
    inner: RawHistogram,
}

/// Duration distributions split by `N` labels with values from the code.
#[derive(Debug, Clone)]
pub struct LatencyHistogramVec<const N: usize> {
    names: [&'static str; N],
    family: HistogramFamily<N>,
}

impl MetricsRegistry {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(RegistryState {
                registry: Registry::with_prefix(PREFIX),
                handles: HashMap::new(),
            })),
        }
    }

    /// Registers a counter; it is exported as `facepay_<name>_total`.
    pub fn counter(
        &self,
        name: &'static str,
        help: &'static str,
    ) -> Counter {
        self.register(name, help, || {
            let counter = Counter::default();
            let raw = counter.inner.clone();

            (counter, raw)
        })
    }

    pub fn counter_vec<const N: usize>(
        &self,
        name: &'static str,
        help: &'static str,
        label_names: [&'static str; N],
    ) -> CounterVec<N> {
        self.register(name, help, || {
            let family = Family::default();
            let vec = CounterVec {
                names: label_names,
                family: family.clone(),
            };

            (vec, family)
        })
    }

    pub fn gauge(
        &self,
        name: &'static str,
        help: &'static str,
    ) -> Gauge {
        self.register(name, help, || {
            let gauge = Gauge::default();
            let raw = gauge.inner.clone();

            (gauge, raw)
        })
    }

    pub fn gauge_vec<const N: usize>(
        &self,
        name: &'static str,
        help: &'static str,
        label_names: [&'static str; N],
    ) -> GaugeVec<N> {
        self.register(name, help, || {
            let family = Family::default();
            let vec = GaugeVec {
                names: label_names,
                family: family.clone(),
            };

            (vec, family)
        })
    }

    /// Registers a duration histogram; `name` should end in `_seconds`.
    pub fn latency(
        &self,
        name: &'static str,
        help: &'static str,
    ) -> LatencyHistogram {
        self.register(name, help, || {
            let histogram = LatencyHistogram {
                inner: latency_histogram(),
            };
            let raw = histogram.inner.clone();

            (histogram, raw)
        })
    }

    pub fn latency_vec<const N: usize>(
        &self,
        name: &'static str,
        help: &'static str,
        label_names: [&'static str; N],
    ) -> LatencyHistogramVec<N> {
        self.register(name, help, || {
            let family: HistogramFamily<N> =
                Family::new_with_constructor(latency_histogram as fn() -> RawHistogram);
            let vec = LatencyHistogramVec {
                names: label_names,
                family: family.clone(),
            };

            (vec, family)
        })
    }

    /// The whole registry in the `OpenMetrics` text format, ending with `# EOF`.
    pub fn render(&self) -> Result<String, std::fmt::Error> {
        let state = self.lock();
        let mut text = String::new();

        encode(&mut text, &state.registry)?;

        Ok(text)
    }

    fn register<Handle, Raw>(
        &self,
        name: &'static str,
        help: &'static str,
        create: impl FnOnce() -> (Handle, Raw),
    ) -> Handle
    where
        Handle: Clone + Send + 'static,
        Raw: Metric,
    {
        let mut state = self.lock();

        if let Some(existing) = state.handles.get(name) {
            if let Some(handle) = existing.downcast_ref::<Handle>() {
                return handle.clone();
            }

            tracing::error!(
                metric = name,
                "metric name is already registered with another kind; this one is not exported"
            );

            return create().0;
        }

        let (handle, raw) = create();

        state.registry.register(name, help, raw);
        state.handles.insert(name, Box::new(handle.clone()));

        handle
    }

    fn lock(&self) -> MutexGuard<'_, RegistryState> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Default for MetricsRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for MetricsRegistry {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter
            .debug_struct("MetricsRegistry")
            .field("metrics", &self.lock().handles.len())
            .finish()
    }
}

impl Counter {
    pub fn inc(&self) {
        self.inner.inc();
    }

    pub fn inc_by(
        &self,
        amount: u64,
    ) {
        self.inner.inc_by(amount);
    }

    pub fn get(&self) -> u64 {
        self.inner.get()
    }
}

impl<const N: usize> CounterVec<N> {
    pub fn inc(
        &self,
        values: [&'static str; N],
    ) {
        self.inc_by(values, 1);
    }

    pub fn inc_by(
        &self,
        values: [&'static str; N],
        amount: u64,
    ) {
        self.family
            .get_or_create(&label_set(self.names, values))
            .inc_by(amount);
    }

    /// The current count of one series; zero when it was never touched.
    pub fn get(
        &self,
        values: [&'static str; N],
    ) -> u64 {
        self.family
            .get(&label_set(self.names, values))
            .map_or(0, |counter| counter.get())
    }
}

impl Gauge {
    pub fn set(
        &self,
        value: i64,
    ) {
        self.inner.set(value);
    }

    /// Sets a count or a size, saturating at `i64::MAX`.
    pub fn set_count(
        &self,
        value: usize,
    ) {
        self.inner.set(i64::try_from(value).unwrap_or(i64::MAX));
    }

    /// Sets an age or a duration in whole seconds, saturating at `i64::MAX`.
    pub fn set_seconds(
        &self,
        value: Duration,
    ) {
        self.inner
            .set(i64::try_from(value.as_secs()).unwrap_or(i64::MAX));
    }

    pub fn inc(&self) {
        self.inner.inc();
    }

    pub fn dec(&self) {
        self.inner.dec();
    }

    pub fn get(&self) -> i64 {
        self.inner.get()
    }
}

impl<const N: usize> GaugeVec<N> {
    pub fn set(
        &self,
        values: [&'static str; N],
        value: i64,
    ) {
        self.family
            .get_or_create(&label_set(self.names, values))
            .set(value);
    }

    pub fn inc(
        &self,
        values: [&'static str; N],
    ) {
        self.family
            .get_or_create(&label_set(self.names, values))
            .inc();
    }

    pub fn dec(
        &self,
        values: [&'static str; N],
    ) {
        self.family
            .get_or_create(&label_set(self.names, values))
            .dec();
    }

    pub fn get(
        &self,
        values: [&'static str; N],
    ) -> i64 {
        self.family
            .get(&label_set(self.names, values))
            .map_or(0, |gauge| gauge.get())
    }
}

impl LatencyHistogram {
    pub fn observe(
        &self,
        elapsed: Duration,
    ) {
        self.inner.observe(elapsed.as_secs_f64());
    }
}

impl<const N: usize> LatencyHistogramVec<N> {
    pub fn observe(
        &self,
        values: [&'static str; N],
        elapsed: Duration,
    ) {
        self.family
            .get_or_create(&label_set(self.names, values))
            .observe(elapsed.as_secs_f64());
    }
}

fn latency_histogram() -> RawHistogram {
    RawHistogram::new(LATENCY_BUCKETS_SECONDS)
}

fn label_set<const N: usize>(
    names: [&'static str; N],
    values: [&'static str; N],
) -> LabelSet<N> {
    std::array::from_fn(|index| (names[index], values[index]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TestLogging;

    #[test]
    fn a_registry_renders_every_kind_in_openmetrics_text() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let registry = MetricsRegistry::new();
        let plain = registry.counter("probe_events", "Events seen by the probe.");
        let split = registry.counter_vec("probe_outcomes", "Outcomes by kind.", ["outcome"]);
        let depth = registry.gauge("probe_queue_depth", "Items waiting.");
        let in_flight = registry.gauge_vec("probe_in_flight", "Work running.", ["subject"]);
        let latency = registry.latency("probe_latency_seconds", "How long a probe takes.");
        let routes =
            registry.latency_vec("probe_route_latency_seconds", "Latency by route", ["route"]);

        plain.inc();
        split.inc(["matched"]);
        split.inc_by(["refused"], 2);
        depth.set_count(3);
        in_flight.inc(["facepay.identity.v1.identify"]);
        latency.observe(Duration::from_millis(30));
        routes.observe(["identify"], Duration::from_millis(30));

        let text = registry.render().unwrap();

        assert!(
            text.contains("# TYPE facepay_probe_events counter"),
            "{text}"
        );
        assert!(text.contains("facepay_probe_events_total 1"), "{text}");
        assert!(text.contains(r#"facepay_probe_outcomes_total{outcome="refused"} 2"#));
        assert!(text.contains("facepay_probe_queue_depth 3"));
        assert!(
            text.contains(r#"facepay_probe_in_flight{subject="facepay.identity.v1.identify"} 1"#)
        );
        assert!(text.contains("# TYPE facepay_probe_latency_seconds histogram"));
        assert!(text.contains(r#"facepay_probe_latency_seconds_bucket{le="0.05"} 1"#));
        assert!(text.contains(r#"facepay_probe_route_latency_seconds_count{route="identify"} 1"#));
        assert!(text.ends_with("# EOF\n"));
        assert_eq!(split.get(["refused"]), 2);
        assert_eq!(split.get(["ambiguous"]), 0);
    }

    #[test]
    fn asking_twice_for_a_metric_shares_it_and_a_kind_clash_is_not_exported() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let registry = MetricsRegistry::new();
        let first = registry.counter("probe_shared", "Shared.");
        let second = registry.counter("probe_shared", "Shared.");
        let clash = registry.gauge("probe_shared", "Not a counter.");

        first.inc();
        second.inc();
        clash.set(42);

        let text = registry.render().unwrap();

        assert_eq!(first.get(), 2);
        assert_eq!(text.matches("# TYPE facepay_probe_shared").count(), 1);
        assert!(!text.contains("42"), "{text}");
    }

    #[test]
    fn repeated_scrapes_and_cloned_registries_render_consistently() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let registry = MetricsRegistry::default();
        let clone = registry.clone();
        let counter = registry.counter("scrape_hits", "Hits.");
        let gauge = clone.gauge("scrape_depth", "Depth.");

        counter.inc_by(5);
        gauge.set(10);
        gauge.dec();
        gauge.inc();

        let first = registry.render().unwrap();
        let second = clone.render().unwrap();

        assert_eq!(first, second);
        assert!(first.contains("facepay_scrape_hits_total 5"), "{first}");
        assert!(first.contains("facepay_scrape_depth 10"), "{first}");
        assert!(first.ends_with("# EOF\n"));
        assert!(format!("{registry:?}").contains("metrics: 2"));
    }

    #[test]
    fn gauges_saturate_and_histograms_cover_extreme_durations() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let registry = MetricsRegistry::new();
        let count_gauge = registry.gauge("sat_count", "Saturating count.");
        let age_gauge = registry.gauge("sat_age", "Saturating age.");
        let vec_gauge = registry.gauge_vec("slot_gauge", "Slots.", ["slot"]);
        let latency = registry.latency("tail_latency_seconds", "Tail.");

        count_gauge.set_count(usize::MAX);
        age_gauge.set_seconds(Duration::from_secs(42));
        vec_gauge.set(["a"], 3);
        vec_gauge.dec(["a"]);
        vec_gauge.inc(["b"]);
        latency.observe(Duration::ZERO);
        latency.observe(Duration::from_secs(200));

        assert_eq!(count_gauge.get(), i64::MAX);
        assert_eq!(age_gauge.get(), 42);
        assert_eq!(vec_gauge.get(["a"]), 2);
        assert_eq!(vec_gauge.get(["b"]), 1);
        assert_eq!(vec_gauge.get(["untouched"]), 0);

        let text = registry.render().unwrap();

        assert!(
            text.contains(r#"facepay_tail_latency_seconds_bucket{le="+Inf"} 2"#),
            "{text}"
        );
        assert!(
            text.contains("facepay_tail_latency_seconds_count 2"),
            "{text}"
        );
    }
}
