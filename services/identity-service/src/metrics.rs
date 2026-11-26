//! What the identity service reports to Prometheus: latency and outcome of identification and
//! enrollment. Scores, user ids and template ids are never labels.

use facepay_platform::MetricsRegistry;
use facepay_platform::metrics::CounterVec;
use facepay_platform::metrics::LatencyHistogramVec;
use facepay_proto::facepay::common::v1::Decision;
use facepay_proto::facepay::common::v1::Outcome;
use std::time::Duration;

/// The operations measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Operation {
    Identify,
    Enroll,
}

/// The identity service's metrics. Cloning shares the series.
#[derive(Debug, Clone)]
pub struct IdentityMetrics {
    answers: CounterVec<3>,
    latency: LatencyHistogramVec<1>,
}

impl Operation {
    const fn label(self) -> &'static str {
        match self {
            Self::Identify => "identify",
            Self::Enroll => "enroll",
        }
    }
}

impl IdentityMetrics {
    pub fn new(registry: &MetricsRegistry) -> Self {
        Self {
            answers: registry.counter_vec(
                "identity_answers",
                "Identification and enrollment answers by operation, outcome and decision",
                ["operation", "outcome", "decision"],
            ),
            latency: registry.latency_vec(
                "identity_duration_seconds",
                "Time to answer an identification or an enrollment",
                ["operation"],
            ),
        }
    }

    /// Metrics nobody scrapes, for an engine built without a registry.
    pub(crate) fn detached() -> Self {
        Self::new(&MetricsRegistry::new())
    }

    pub(crate) fn answered(
        &self,
        operation: Operation,
        outcome: i32,
        decision: i32,
        elapsed: Duration,
    ) {
        self.answers.inc([
            operation.label(),
            Self::outcome_label(outcome),
            Self::decision_label(decision),
        ]);
        self.latency.observe([operation.label()], elapsed);
    }

    pub fn answers(
        &self,
        operation: &'static str,
        outcome: &'static str,
        decision: &'static str,
    ) -> u64 {
        self.answers.get([operation, outcome, decision])
    }

    pub(crate) fn outcome_label(outcome: i32) -> &'static str {
        match Outcome::try_from(outcome) {
            Ok(Outcome::Ok) => "ok",
            Ok(Outcome::Rejected) => "rejected",
            Ok(Outcome::Unavailable) => "unavailable",
            Ok(Outcome::InternalError) => "internal_error",
            _ => "unspecified",
        }
    }

    pub(crate) fn decision_label(decision: i32) -> &'static str {
        match Decision::try_from(decision) {
            Ok(Decision::Matched) => "matched",
            Ok(Decision::NotFound) => "not_found",
            Ok(Decision::Ambiguous) => "ambiguous",
            Ok(Decision::LivenessFailed) => "liveness_failed",
            Ok(Decision::QualityRejected) => "quality_rejected",
            Ok(Decision::ModelIncompatible) => "model_incompatible",
            _ => "none",
        }
    }
}
