//! What the biometric worker reports to Prometheus: refusals by reason, the photo queue and
//! model latency. No score, vector or image property is ever a label or a value here.

use facepay_platform::MetricsRegistry;
use facepay_platform::metrics::CounterVec;
use facepay_platform::metrics::Gauge;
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

/// The worker's metrics. Cloning shares the series.
#[derive(Debug, Clone)]
pub struct WorkerMetrics {
    quality_refusals: CounterVec<1>,
    liveness_refusals: CounterVec<1>,
    queue_refusals: CounterVec<1>,
    queue_depth: Gauge,
    inference: LatencyHistogramVec<1>,
}

impl WorkerMetrics {
    pub fn new(registry: &MetricsRegistry) -> Self {
        Self {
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
        }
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
