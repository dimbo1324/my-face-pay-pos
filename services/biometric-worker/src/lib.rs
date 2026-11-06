//! Server-side face processing: re-check liveness and compute the reference embedding.
//!
//! The model sits behind [`Embedder`] and [`LivenessChecker`]. Real implementations arrive
//! in stage S4; until then the service binary refuses to start (fail closed), and tests use
//! the deterministic stand-ins from [`testing`].

mod engine;
mod models;
#[cfg(any(test, feature = "testing"))]
pub mod testing;

pub use engine::QualityLimits;
pub use engine::WorkerEngine;
use facepay_messaging::Handler;
use facepay_messaging::typed_handler;
use facepay_proto::Subject;
use facepay_proto::facepay::biometrics::v1::ExtractResponse;
use facepay_proto::facepay::common::v1::Decision;
use facepay_proto::facepay::common::v1::Outcome;
pub use models::Embedder;
pub use models::LivenessChecker;
pub use models::ModelError;
use std::sync::Arc;

pub const SERVICE: &str = "biometric-worker";

/// The subjects this service answers, with their handlers.
pub fn handlers(engine: Arc<WorkerEngine>) -> Vec<(Subject, Handler)> {
    let refusal = ExtractResponse {
        outcome: Outcome::Rejected as i32,
        refusal: Decision::QualityRejected as i32,
        ..ExtractResponse::default()
    };

    vec![(
        Subject::EXTRACT,
        typed_handler(
            move |request| {
                let engine = Arc::clone(&engine);

                async move { engine.extract(request).await }
            },
            refusal,
        ),
    )]
}
