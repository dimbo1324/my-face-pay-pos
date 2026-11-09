use facepay_platform::metrics::CounterVec;
use facepay_platform::metrics::GaugeVec;
use facepay_platform::metrics::MetricsRegistry;
use facepay_proto::Subject;

/// Label value for a served subject that is not one of the contract subjects.
const OTHER_SUBJECT: &str = "other";

/// What the dispatch loops of served subjects report: how many handlers run per subject and
/// how often a subject hit its handler limit (E4). The subject label is one of the contract
/// subjects or `other`, never a free-form string.
#[derive(Debug, Clone)]
pub struct DispatcherMetrics {
    saturations: CounterVec<1>,
    in_flight: GaugeVec<1>,
}

impl DispatcherMetrics {
    pub fn new(registry: &MetricsRegistry) -> Self {
        Self {
            saturations: registry.counter_vec(
                "nats_handler_saturations",
                "Times a served subject reached its concurrent handler limit (once per episode).",
                ["subject"],
            ),
            in_flight: registry.gauge_vec(
                "nats_handlers_in_flight",
                "Handlers running now on a served subject.",
                ["subject"],
            ),
        }
    }

    /// Metrics nobody scrapes, for a transport built without a registry.
    pub(crate) fn detached() -> Self {
        Self::new(&MetricsRegistry::new())
    }

    pub(crate) fn subject_label(subject: &str) -> &'static str {
        Subject::ALL
            .iter()
            .find(|known| known.name() == subject)
            .map_or(OTHER_SUBJECT, Subject::name)
    }

    pub(crate) fn saturated(
        &self,
        subject: &'static str,
    ) {
        self.saturations.inc([subject]);
    }

    pub(crate) fn handler_started(
        &self,
        subject: &'static str,
    ) {
        self.in_flight.inc([subject]);
    }

    pub(crate) fn handler_finished(
        &self,
        subject: &'static str,
    ) {
        self.in_flight.dec([subject]);
    }

    pub fn saturations(
        &self,
        subject: &'static str,
    ) -> u64 {
        self.saturations.get([subject])
    }

    pub fn in_flight(
        &self,
        subject: &'static str,
    ) -> i64 {
        self.in_flight.get([subject])
    }
}
