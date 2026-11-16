use facepay_proto::facepay::biometrics::v1::FaceSelection;
use facepay_proto::facepay::biometrics::v1::PhotoFormat;
use facepay_proto::facepay::biometrics::v1::PhotoRefusal;
use facepay_proto::facepay::common::v1::FaceCrop;
use facepay_proto::facepay::common::v1::LivenessResult;
use facepay_proto::facepay::common::v1::ModelRef;
use facepay_proto::facepay::common::v1::QualityReport;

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

/// What a liveness check is given. Today that is the aligned 112x112 crop; the passive models
/// of presentation attack detection are trained on the wider context around a face (the edge of
/// a sheet or a screen, glare, moire), so a wide crop and a short sequence of frames join this
/// struct when the contract carries them. Adding a field here is the only change a check needs.
#[derive(Debug, Clone, Copy)]
pub struct LivenessInput<'a> {
    pub aligned: &'a FaceCrop,
}

/// Presentation attack detection on the server. A real model is CPU-heavy, so the engine calls
/// it on the blocking pool; an implementation may block.
pub trait LivenessChecker: Send + Sync + 'static {
    fn check(
        &self,
        input: &LivenessInput<'_>,
    ) -> Result<LivenessResult, ModelError>;
}

/// A face the detector found, in the pixel coordinates of the image it was given.
#[derive(Debug, Clone, PartialEq)]
pub struct Detection {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub score: f32,
    /// Five landmarks as x, y pairs: eye on the image's left, eye on its right, nose, mouth
    /// corner on the left, mouth corner on the right.
    pub landmarks: [f32; 10],
}

impl Detection {
    pub fn width(&self) -> f32 {
        self.right - self.left
    }

    pub fn height(&self) -> f32 {
        self.bottom - self.top
    }
}

/// Finds faces in a decoded photo. Inference is CPU-heavy, so the engine calls it on the
/// blocking pool.
pub trait Detector: Send + Sync + 'static {
    fn detect(
        &self,
        image: &image::RgbImage,
    ) -> Result<Vec<Detection>, ModelError>;
}

/// A face cut out of a photo and ready for the extraction path.
#[derive(Debug, Clone, PartialEq)]
pub struct NormalizedFace {
    pub crop: FaceCrop,
    pub quality: QualityReport,
    /// Faces the detector found in the whole photo.
    pub faces_found: u32,
}

#[derive(Debug, thiserror::Error)]
pub enum NormalizeError {
    #[error("the photo was refused: {reason:?}")]
    Refused {
        reason: PhotoRefusal,
        faces_found: u32,
    },
    #[error(transparent)]
    Failed(#[from] ModelError),
}

/// Turns a photo into the aligned 112×112 crop the extraction path expects: decode, detect,
/// choose the face the caller asked for, align. The photo is only read, never kept.
pub trait FaceNormalizer: Send + Sync + 'static {
    fn normalize(
        &self,
        photo: &[u8],
        format: PhotoFormat,
        selection: FaceSelection,
    ) -> Result<NormalizedFace, NormalizeError>;
}
