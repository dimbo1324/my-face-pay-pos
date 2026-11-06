use facepay_proto::facepay::common::v1::FaceCrop;
use facepay_proto::facepay::common::v1::LivenessResult;
use facepay_proto::facepay::common::v1::ModelRef;

#[derive(Debug, thiserror::Error)]
pub enum ModelError {
    #[error("model inference failed: {0}")]
    Inference(String),
}

/// Turns an aligned crop into a face embedding. Inference is CPU-heavy, so the engine
/// calls it on the blocking pool.
pub trait Embedder: Send + Sync + 'static {
    /// The model and preprocessing behind the vectors; embeddings are comparable only
    /// within one reference.
    fn model(&self) -> ModelRef;

    fn embed(
        &self,
        crop: &FaceCrop,
    ) -> Result<Vec<f32>, ModelError>;
}

/// Presentation attack detection on the server.
pub trait LivenessChecker: Send + Sync + 'static {
    fn check(
        &self,
        crop: &FaceCrop,
    ) -> Result<LivenessResult, ModelError>;
}
