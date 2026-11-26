use crate::Embedder;
use crate::ModelError;
use facepay_platform::hex_lower;
use facepay_proto::facepay::common::v1::FaceCrop;
use facepay_proto::facepay::common::v1::ModelRef;
use sha2::Digest;
use sha2::Sha256;
use std::path::Path;
use std::sync::Arc;
use tract_onnx::prelude::DatumExt;
use tract_onnx::prelude::Framework;
use tract_onnx::prelude::InferenceModelExt;
use tract_onnx::prelude::IntoRunnable;
use tract_onnx::prelude::Tensor;
use tract_onnx::prelude::TypedRunnableModel;
use tract_onnx::prelude::tvec;

const SIDE: usize = 112;
pub(crate) const RGB_CHANNELS: usize = 3;
pub(crate) const PROBE_PIXEL_VALUE: f32 = 128.0;

#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    #[error("cannot read the model file: {0}")]
    Unreadable(#[from] std::io::Error),
    #[error("model checksum mismatch: expected {expected}, found {actual}")]
    ChecksumMismatch { expected: String, actual: String },
    #[error("cannot prepare the model: {0}")]
    Invalid(String),
    #[error("the model produces {actual} values, expected {expected}")]
    DimensionMismatch { expected: u32, actual: usize },
}

/// `SFace` (`MobileFaceNet`) from the `OpenCV` Zoo: a 112×112 RGB crop in, 128 values out.
/// The input is fed as raw 0..255 floats in RGB planar order, as `OpenCV` does for its
/// `FaceRecognizerSF`. The output is L2-normalised by the engine, not here.
pub struct SfaceEmbedder {
    plan: Arc<TypedRunnableModel>,
    model: ModelRef,
}

impl std::fmt::Debug for SfaceEmbedder {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter
            .debug_struct("SfaceEmbedder")
            .field("model", &self.model)
            .finish_non_exhaustive()
    }
}

impl SfaceEmbedder {
    /// Loads the weights only if their SHA-256 equals `expected_sha256`, then runs one probe
    /// inference to prove the output has `model.dimension` values.
    ///
    /// # Errors
    ///
    /// Fails when the file is unreadable, its checksum differs, the graph cannot be
    /// prepared, or the output length is not `model.dimension`.
    #[tracing::instrument(skip_all, fields(model_id = %model.model_id, model_version = %model.model_version))]
    pub fn load(
        path: &Path,
        expected_sha256: &str,
        model: ModelRef,
    ) -> Result<Self, LoadError> {
        let plan = load_verified_nchw_model(path, expected_sha256, SIDE)?;
        let embedder = Self { plan, model };
        let probe = embedder.run(&vec![PROBE_PIXEL_VALUE; SIDE * SIDE * RGB_CHANNELS])?;

        if probe.len() != embedder.model.dimension as usize {
            return Err(LoadError::DimensionMismatch {
                expected: embedder.model.dimension,
                actual: probe.len(),
            });
        }

        tracing::info!(dimension = probe.len(), "face model loaded");

        Ok(embedder)
    }

    fn run(
        &self,
        planar: &[f32],
    ) -> Result<Vec<f32>, LoadError> {
        let input = Tensor::from_shape(&[1, RGB_CHANNELS, SIDE, SIDE], planar)
            .map_err(|error| LoadError::Invalid(error.to_string()))?;
        let outputs = self
            .plan
            .run(tvec!(input.into()))
            .map_err(|error| LoadError::Invalid(error.to_string()))?;
        let values = outputs[0]
            .to_plain_array_view::<f32>()
            .map_err(|error| LoadError::Invalid(error.to_string()))?;

        Ok(values.iter().copied().collect())
    }
}

impl Embedder for SfaceEmbedder {
    fn model(&self) -> ModelRef {
        self.model.clone()
    }

    fn embed(
        &self,
        crop: &FaceCrop,
    ) -> Result<Vec<f32>, ModelError> {
        let pixels = SIDE * SIDE;
        let mut planar = vec![0_f32; pixels * RGB_CHANNELS];

        for (index, pixel) in crop
            .data
            .as_chunks::<RGB_CHANNELS>()
            .0
            .iter()
            .take(pixels)
            .enumerate()
        {
            planar[index] = f32::from(pixel[0]);
            planar[pixels + index] = f32::from(pixel[1]);
            planar[2 * pixels + index] = f32::from(pixel[2]);
        }

        self.run(&planar)
            .map_err(|error| ModelError::Inference(error.to_string()))
    }
}

/// Reads a model file, checks its SHA-256 against `expected_sha256`, and compiles it for a
/// fixed `1x3x{side}x{side}` float input.
pub(crate) fn load_verified_nchw_model(
    path: &Path,
    expected_sha256: &str,
    side: usize,
) -> Result<Arc<TypedRunnableModel>, LoadError> {
    let bytes = verified_model_bytes(path, expected_sha256)?;

    tract_onnx::onnx()
        .model_for_read(&mut &bytes[..])
        .and_then(|model| model.with_input_fact(0, f32::fact([1, RGB_CHANNELS, side, side]).into()))
        .and_then(InferenceModelExt::into_optimized)
        .and_then(IntoRunnable::into_runnable)
        .map_err(|error| LoadError::Invalid(error.to_string()))
}

/// Reads a model file and returns its bytes only if their SHA-256 equals `expected_sha256`.
pub(crate) fn verified_model_bytes(
    path: &Path,
    expected_sha256: &str,
) -> Result<Vec<u8>, LoadError> {
    let bytes = std::fs::read(path)?;
    let actual = hex_lower(&Sha256::digest(&bytes));

    if !actual.eq_ignore_ascii_case(expected_sha256) {
        return Err(LoadError::ChecksumMismatch {
            expected: expected_sha256.to_owned(),
            actual,
        });
    }

    Ok(bytes)
}
