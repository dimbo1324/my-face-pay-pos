//! What the biometric worker reports to Prometheus: refusals by reason, the photo queue and
//! model latency. No score, vector or image property is ever a label or a value here.

use facepay_platform::MetricsRegistry;
use facepay_platform::metrics::CounterVec;
use facepay_platform::metrics::Gauge;
use facepay_platform::metrics::LatencyHistogram;
use facepay_platform::metrics::LatencyHistogramVec;
use facepay_proto::facepay::common::v1::LivenessVerdict;
use std::time::Duration;

/// Why a crop was refused before any model ran.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum QualityRefusal {
    InvalidCrop,
    InvalidContext,
    NoQualityReport,
    BelowLimits,
}

/// A step that runs a model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Inference {
    Embedding,
    PhotoDetection,
    Liveness,
}

/// Why a photo did not get a processing slot (E4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum QueueRefusalKind {
    Full,
    Timeout,
}

/// The series of the inference gate: how many model runs may go at once, how many do, how many
/// wait and what was refused.
#[derive(Debug, Clone)]
pub(crate) struct GateMetrics {
    limit: Gauge,
    in_flight: Gauge,
    queue_depth: Gauge,
    refusals: CounterVec<1>,
    wait: LatencyHistogram,
    limit_changes: CounterVec<1>,
}

/// The worker's metrics. Cloning shares the series.
#[derive(Debug, Clone)]
pub struct WorkerMetrics {
    gate: GateMetrics,
    quality_refusals: CounterVec<1>,
    liveness_refusals: CounterVec<1>,
    queue_refusals: CounterVec<1>,
    queue_depth: Gauge,
    inference: LatencyHistogramVec<1>,
    calibrated_alone: Gauge,
    calibrated_loaded: Gauge,
    inference_target: Gauge,
}

impl WorkerMetrics {
    pub fn new(registry: &MetricsRegistry) -> Self {
        Self {
            gate: GateMetrics::new(registry),
            quality_refusals: registry.counter_vec(
                "worker_quality_refusals",
                "Crops refused before any model ran, by reason",
                ["reason"],
            ),
            liveness_refusals: registry.counter_vec(
                "worker_liveness_refusals",
                "Extractions refused by the server liveness check, by verdict",
                ["verdict"],
            ),
            queue_refusals: registry.counter_vec(
                "worker_photo_queue_refusals",
                "Photos refused because the processing line was full or the wait timed out",
                ["reason"],
            ),
            queue_depth: registry.gauge(
                "worker_photo_queue_depth",
                "Photos waiting for a free processing slot now",
            ),
            inference: registry.latency_vec(
                "worker_inference_duration_seconds",
                "Time spent in a model run, by step",
                ["step"],
            ),
            calibrated_alone: registry.gauge(
                "worker_calibration_alone_milliseconds",
                "90th percentile of one model run alone, measured at start on a synthetic frame",
            ),
            calibrated_loaded: registry.gauge(
                "worker_calibration_loaded_milliseconds",
                "90th percentile of one model run with every slot busy, measured at start",
            ),
            inference_target: registry.gauge(
                "worker_inference_target_milliseconds",
                "90th percentile of one model run the limit regulator aims at",
            ),
        }
    }

    /// What the measurement at start found; zero for what was not measured.
    pub(crate) fn calibrated(
        &self,
        alone: Duration,
        loaded: Duration,
    ) {
        self.calibrated_alone.set(Self::millis(alone));
        self.calibrated_loaded.set(Self::millis(loaded));
    }

    /// The latency the regulator aims at.
    pub(crate) fn target(
        &self,
        target: Duration,
    ) {
        self.inference_target.set(Self::millis(target));
    }

    fn millis(duration: Duration) -> i64 {
        i64::try_from(duration.as_millis()).unwrap_or(i64::MAX)
    }

    /// Metrics nobody scrapes, for an engine built without a registry.
    pub(crate) fn detached() -> Self {
        Self::new(&MetricsRegistry::new())
    }

    pub(crate) fn quality_refused(
        &self,
        refusal: QualityRefusal,
    ) {
        let reason = match refusal {
            QualityRefusal::InvalidCrop => "invalid_crop",
            QualityRefusal::InvalidContext => "invalid_context",
            QualityRefusal::NoQualityReport => "no_quality_report",
            QualityRefusal::BelowLimits => "below_limits",
        };

        self.quality_refusals.inc([reason]);
    }

    pub(crate) fn liveness_refused(
        &self,
        verdict: i32,
    ) {
        let verdict = match LivenessVerdict::try_from(verdict) {
            Ok(LivenessVerdict::Spoof) => "spoof",
            Ok(LivenessVerdict::Uncertain) => "uncertain",
            Ok(LivenessVerdict::Live) => "live",
            _ => "unspecified",
        };

        self.liveness_refusals.inc([verdict]);
    }

    pub(crate) fn queue_refused(
        &self,
        refusal: QueueRefusalKind,
    ) {
        let reason = match refusal {
            QueueRefusalKind::Full => "full",
            QueueRefusalKind::Timeout => "timeout",
        };

        self.queue_refusals.inc([reason]);
    }

    pub(crate) fn gate(&self) -> GateMetrics {
        self.gate.clone()
    }

    pub(crate) fn queue_depth(&self) -> Gauge {
        self.queue_depth.clone()
    }

    pub(crate) fn inferred(
        &self,
        step: Inference,
        elapsed: Duration,
    ) {
        let step = match step {
            Inference::Embedding => "embedding",
            Inference::PhotoDetection => "photo_detection",
            Inference::Liveness => "liveness",
        };

        self.inference.observe([step], elapsed);
    }

    pub fn quality_refusals(&self) -> u64 {
        [
            "invalid_crop",
            "invalid_context",
            "no_quality_report",
            "below_limits",
        ]
        .into_iter()
        .map(|reason| self.quality_refusals.get([reason]))
        .sum()
    }

    pub fn liveness_refusals(&self) -> u64 {
        ["spoof", "uncertain", "live", "unspecified"]
            .into_iter()
            .map(|verdict| self.liveness_refusals.get([verdict]))
            .sum()
    }
}

impl GateMetrics {
    pub(crate) fn new(registry: &MetricsRegistry) -> Self {
        Self {
            limit: registry.gauge(
                "worker_inference_limit",
                "Model runs allowed at the same time now",
            ),
            in_flight: registry.gauge(
                "worker_inference_in_flight",
                "Model runs holding a slot now",
            ),
            queue_depth: registry.gauge(
                "worker_inference_queue_depth",
                "Requests waiting for a model slot now",
            ),
            refusals: registry.counter_vec(
                "worker_inference_refusals",
                "Requests refused because the model slots were busy and the line was full or too slow",
                ["reason"],
            ),
            wait: registry.latency(
                "worker_inference_wait_seconds",
                "Time a request waited for a model slot",
            ),
            limit_changes: registry.counter_vec(
                "worker_inference_limit_changes",
                "Changes of the model slot limit, by direction",
                ["direction"],
            ),
        }
    }

    pub(crate) fn limit(&self) -> &Gauge {
        &self.limit
    }

    pub(crate) fn in_flight(&self) -> &Gauge {
        &self.in_flight
    }

    pub(crate) fn queue_depth(&self) -> &Gauge {
        &self.queue_depth
    }

    pub(crate) fn wait(&self) -> &LatencyHistogram {
        &self.wait
    }

    pub(crate) fn refused(
        &self,
        reason: &'static str,
    ) {
        self.refusals.inc([reason]);
    }

    pub(crate) fn limit_changed(
        &self,
        direction: &'static str,
    ) {
        self.limit_changes.inc([direction]);
    }

    #[cfg(test)]
    pub(crate) fn refusals(
        &self,
        reason: &'static str,
    ) -> u64 {
        self.refusals.get([reason])
    }

    #[cfg(test)]
    pub(crate) fn limit_changes(
        &self,
        direction: &'static str,
    ) -> u64 {
        self.limit_changes.get([direction])
    }
}
