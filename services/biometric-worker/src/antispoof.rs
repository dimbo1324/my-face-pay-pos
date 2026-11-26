//! Passive presentation attack detection with `MiniFASNet` (Silent-Face-Anti-Spoofing,
//! Apache-2.0; see `models-storage/README.md`).
//!
//! The check follows the authors' own inference: find the face in the wide view the terminal
//! sent, cut the face box widened 2.7 and 4.0 times (moved inside the image, never past
//! it), resize each cut to 80x80 with bilinear sampling, feed it as BGR planes of raw 0..255
//! values, and average the softmax of the two networks. Class 1 is a live face. A crop
//! without a wide view, or a view with no face, is `UNCERTAIN`: the chain refuses it.

use crate::Detection;
use crate::Detector;
use crate::LivenessChecker;
use crate::LivenessInput;
use crate::LoadError;
use crate::ModelError;
use crate::onnx::PROBE_PIXEL_VALUE;
use crate::onnx::RGB_CHANNELS;
use crate::onnx::load_verified_nchw_model;
use facepay_proto::facepay::common::v1::LivenessResult;
use facepay_proto::facepay::common::v1::LivenessVerdict;
use image::RgbImage;
use std::path::Path;
use std::sync::Arc;
use tract_onnx::prelude::Tensor;
use tract_onnx::prelude::TypedRunnableModel;
use tract_onnx::prelude::tvec;

/// Side of the square input of both networks.
pub const PATCH_SIDE: usize = 80;

const CLASSES: usize = 3;

const LIVE_CLASS: usize = 1;

const V2_PATCH_SCALE: f32 = 2.7;

const V1SE_PATCH_SCALE: f32 = 4.0;

const FALLBACK_CANVAS_SCALE: u32 = 2;

const PIXEL_CENTER_OFFSET: f32 = 0.5;

const MODEL_ID: &str = "minifasnet";

const MODEL_VERSION: &str = "v2-2.7+v1se-4.0";

/// One network of the fusion: three logits for a `1x3x80x80` input of BGR planes holding raw
/// 0..255 values. Inference is CPU-heavy and may block.
pub trait PatchClassifier: Send + Sync + 'static {
    fn logits(
        &self,
        planar: &[f32],
    ) -> Result<[f32; CLASSES], ModelError>;
}

/// A `MiniFASNet` network converted to ONNX (`models-storage/convert_to_onnx.py`), on `tract`.
pub struct OnnxPatchClassifier {
    plan: Arc<TypedRunnableModel>,
}

impl std::fmt::Debug for OnnxPatchClassifier {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter
            .debug_struct("OnnxPatchClassifier")
            .finish_non_exhaustive()
    }
}

impl OnnxPatchClassifier {
    /// Loads the network only if its SHA-256 equals `expected_sha256`, then runs one probe to
    /// prove it answers with three finite logits.
    ///
    /// # Errors
    ///
    /// Fails when the file is unreadable, its checksum differs, the graph cannot be prepared,
    /// or the probe does not give three finite values.
    #[tracing::instrument(skip_all, fields(path = %path.display()))]
    pub fn load(
        path: &Path,
        expected_sha256: &str,
    ) -> Result<Self, LoadError> {
        let plan = load_verified_nchw_model(path, expected_sha256, PATCH_SIDE)?;
        let classifier = Self { plan };
        let probe = classifier
            .logits(&vec![
                PROBE_PIXEL_VALUE;
                RGB_CHANNELS * PATCH_SIDE * PATCH_SIDE
            ])
            .map_err(|error| LoadError::Invalid(error.to_string()))?;

        if !probe.iter().all(|value| value.is_finite()) {
            return Err(LoadError::Invalid(
                "the liveness model gave a value that is not a number".to_owned(),
            ));
        }

        tracing::info!("liveness model loaded");

        Ok(classifier)
    }
}

impl PatchClassifier for OnnxPatchClassifier {
    fn logits(
        &self,
        planar: &[f32],
    ) -> Result<[f32; CLASSES], ModelError> {
        let failed = |error: &dyn std::fmt::Display| ModelError::Inference(error.to_string());
        let input = Tensor::from_shape(&[1, RGB_CHANNELS, PATCH_SIDE, PATCH_SIDE], planar)
            .map_err(|e| failed(&e))?;
        let outputs = self.plan.run(tvec!(input.into())).map_err(|e| failed(&e))?;
        let values = outputs[0]
            .to_plain_array_view::<f32>()
            .map_err(|e| failed(&e))?;
        let mut logits = [0.0; CLASSES];

        if values.len() != CLASSES {
            return Err(ModelError::Inference(format!(
                "the liveness model gave {} values, expected {CLASSES}",
                values.len()
            )));
        }

        for (slot, value) in logits.iter_mut().zip(values.iter()) {
            *slot = *value;
        }

        Ok(logits)
    }
}

/// The part of an image one network looks at: the face box widened `scale` times around its
/// centre, shifted to stay inside the image. Corners are inclusive pixel indices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PatchBox {
    left: u32,
    top: u32,
    right: u32,
    bottom: u32,
}

impl PatchBox {
    /// The authors' `CropImage._get_new_box`: the scale is first reduced so the widened box
    /// fits the image, then the box is moved back inside where it sticks out.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "pixel coordinates of an image of at most 512x512; truncation is the reference's int()"
    )]
    pub(crate) fn around(
        face: &Detection,
        width: u32,
        height: u32,
        scale: f32,
    ) -> Option<Self> {
        let (source_width, source_height) = (width as f32, height as f32);
        let (x, y) = (face.left.trunc(), face.top.trunc());
        let box_width = (face.right - face.left + 1.0).trunc();
        let box_height = (face.bottom - face.top + 1.0).trunc();

        if !(box_width > 0.0 && box_height > 0.0 && width > 1 && height > 1) {
            return None;
        }

        let scale = scale
            .min((source_height - 1.0) / box_height)
            .min((source_width - 1.0) / box_width);
        let (new_width, new_height) = (box_width * scale, box_height * scale);
        let (centre_x, centre_y) = (box_width / 2.0 + x, box_height / 2.0 + y);
        let (mut left, mut top) = (centre_x - new_width / 2.0, centre_y - new_height / 2.0);
        let (mut right, mut bottom) = (centre_x + new_width / 2.0, centre_y + new_height / 2.0);

        if left < 0.0 {
            right -= left;
            left = 0.0;
        }

        if top < 0.0 {
            bottom -= top;
            top = 0.0;
        }

        if right > source_width - 1.0 {
            left -= right - source_width + 1.0;
            right = source_width - 1.0;
        }

        if bottom > source_height - 1.0 {
            top -= bottom - source_height + 1.0;
            bottom = source_height - 1.0;
        }

        Some(Self {
            left: left.max(0.0) as u32,
            top: top.max(0.0) as u32,
            right: (right as u32).min(width - 1),
            bottom: (bottom as u32).min(height - 1),
        })
    }

    /// Resizes the box of `image` to 80x80 the way `OpenCV`'s `INTER_LINEAR` does (pixel
    /// centres aligned, no smoothing on the way down, rounded to whole values) and lays it out
    /// as B, G and R planes of raw 0..255 values.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "indices of an image of at most 512x512"
    )]
    pub(crate) fn sample(
        self,
        image: &RgbImage,
    ) -> Vec<f32> {
        let region_width = (self.right - self.left + 1) as f32;
        let region_height = (self.bottom - self.top + 1) as f32;
        let (scale_x, scale_y) = (
            region_width / PATCH_SIDE as f32,
            region_height / PATCH_SIDE as f32,
        );
        let axis = |destination: usize, scale: f32, length: f32| {
            let source = (destination as f32 + PIXEL_CENTER_OFFSET) * scale - PIXEL_CENTER_OFFSET;
            let floor = source.floor();

            if floor < 0.0 {
                (0, 0, 0.0)
            } else if floor >= length - 1.0 {
                let last = (length - 1.0) as u32;

                (last, last, 0.0)
            } else {
                (floor as u32, floor as u32 + 1, source - floor)
            }
        };
        let plane = PATCH_SIDE * PATCH_SIDE;
        let mut planar = vec![0.0; RGB_CHANNELS * plane];

        for row in 0..PATCH_SIDE {
            let (y0, y1, fy) = axis(row, scale_y, region_height);

            for column in 0..PATCH_SIDE {
                let (x0, x1, fx) = axis(column, scale_x, region_width);
                let pixel = |x: u32, y: u32| image.get_pixel(self.left + x, self.top + y).0;
                let (p00, p01, p10, p11) =
                    (pixel(x0, y0), pixel(x1, y0), pixel(x0, y1), pixel(x1, y1));

                for channel in 0..RGB_CHANNELS {
                    let value = f32::from(p00[channel]) * (1.0 - fx) * (1.0 - fy)
                        + f32::from(p01[channel]) * fx * (1.0 - fy)
                        + f32::from(p10[channel]) * (1.0 - fx) * fy
                        + f32::from(p11[channel]) * fx * fy;

                    planar[(RGB_CHANNELS - 1 - channel) * plane + row * PATCH_SIDE + column] =
                        value.round();
                }
            }
        }

        planar
    }
}

/// One network of the fusion and the widening of the face box it was trained on.
pub struct MiniFasPatch {
    scale: f32,
    classifier: Arc<dyn PatchClassifier>,
}

impl std::fmt::Debug for MiniFasPatch {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter
            .debug_struct("MiniFasPatch")
            .field("scale", &self.scale)
            .finish_non_exhaustive()
    }
}

impl MiniFasPatch {
    pub fn new(
        scale: f32,
        classifier: Arc<dyn PatchClassifier>,
    ) -> Self {
        Self { scale, classifier }
    }
}

/// The server's liveness check on the wide view around the face.
pub struct MiniFasLiveness {
    detector: Arc<dyn Detector>,
    patches: Vec<MiniFasPatch>,
    threshold: f32,
}

impl std::fmt::Debug for MiniFasLiveness {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter
            .debug_struct("MiniFasLiveness")
            .field("patches", &self.patches.len())
            .field("threshold", &self.threshold)
            .finish_non_exhaustive()
    }
}

impl MiniFasLiveness {
    /// `threshold` is the averaged probability of class 1 a face needs on top of class 1
    /// winning; it must lie strictly between 0 and 1.
    ///
    /// # Errors
    ///
    /// Refuses a threshold outside (0, 1) and an empty list of networks.
    pub fn new(
        detector: Arc<dyn Detector>,
        patches: Vec<MiniFasPatch>,
        threshold: f32,
    ) -> Result<Self, LoadError> {
        if !(threshold > 0.0 && threshold < 1.0) {
            return Err(LoadError::Invalid(
                "the liveness threshold must lie strictly between 0 and 1".to_owned(),
            ));
        }

        if patches.is_empty() {
            return Err(LoadError::Invalid(
                "the liveness check needs at least one network".to_owned(),
            ));
        }

        Ok(Self {
            detector,
            patches,
            threshold,
        })
    }

    /// Loads the two published networks: `MiniFASNetV2` on the box widened 2.7 times and
    /// `MiniFASNetV1SE` on the box widened 4.0 times.
    ///
    /// # Errors
    ///
    /// Fails like [`OnnxPatchClassifier::load`] and [`MiniFasLiveness::new`].
    pub fn load(
        detector: Arc<dyn Detector>,
        v2: (&Path, &str),
        v1se: (&Path, &str),
        threshold: f32,
    ) -> Result<Self, LoadError> {
        let patches = vec![
            MiniFasPatch::new(
                V2_PATCH_SCALE,
                Arc::new(OnnxPatchClassifier::load(v2.0, v2.1)?),
            ),
            MiniFasPatch::new(
                V1SE_PATCH_SCALE,
                Arc::new(OnnxPatchClassifier::load(v1se.0, v1se.1)?),
            ),
        ];

        Self::new(detector, patches, threshold)
    }

    fn result(
        verdict: LivenessVerdict,
        score: f32,
    ) -> LivenessResult {
        LivenessResult {
            verdict: verdict as i32,
            score,
            model_id: MODEL_ID.to_owned(),
            model_version: MODEL_VERSION.to_owned(),
        }
    }

    /// Faces in the view. The detector stretches every image to its 640-pixel input and
    /// misses a face larger than about half of it, as when the customer stands close; so a view
    /// without a face is searched once more on a canvas twice its size, where the face is
    /// half as large. The image sits at the top-left of that canvas, so the coordinates stay
    /// those of the view.
    fn faces(
        &self,
        image: &RgbImage,
    ) -> Result<Vec<Detection>, ModelError> {
        let faces = self.detector.detect(image)?;

        if !faces.is_empty() {
            return Ok(faces);
        }

        let mut canvas = RgbImage::new(
            image.width() * FALLBACK_CANVAS_SCALE,
            image.height() * FALLBACK_CANVAS_SCALE,
        );

        image::imageops::replace(&mut canvas, image, 0, 0);

        #[allow(clippy::cast_precision_loss, reason = "a view of at most 512x512")]
        let (width, height) = (image.width() as f32, image.height() as f32);

        Ok(self
            .detector
            .detect(&canvas)?
            .into_iter()
            .filter(|face| face.right <= width + 1.0 && face.bottom <= height + 1.0)
            .collect())
    }

    /// The face the customer most likely is: the largest one in the view.
    pub(crate) fn largest(faces: &[Detection]) -> Option<&Detection> {
        faces
            .iter()
            .max_by(|a, b| (a.width() * a.height()).total_cmp(&(b.width() * b.height())))
    }

    fn softmax(logits: [f32; CLASSES]) -> [f32; CLASSES] {
        let peak = logits.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let exponents = logits.map(|value| (value - peak).exp());
        let total: f32 = exponents.iter().sum();

        exponents.map(|value| value / total)
    }

    /// Class 1 must win the averaged probabilities and reach the threshold to be `LIVE`;
    /// class 1 winning below the threshold is `UNCERTAIN`; any other winner is `SPOOF`.
    #[allow(clippy::cast_precision_loss, reason = "two networks")]
    fn decide(
        &self,
        image: &RgbImage,
        face: &Detection,
    ) -> Result<LivenessResult, ModelError> {
        let mut averaged = [0.0; CLASSES];

        for patch in &self.patches {
            let Some(region) = PatchBox::around(face, image.width(), image.height(), patch.scale)
            else {
                return Ok(Self::result(LivenessVerdict::Uncertain, 0.0));
            };
            let probabilities = Self::softmax(patch.classifier.logits(&region.sample(image))?);

            if !probabilities.iter().all(|value| value.is_finite()) {
                return Err(ModelError::Inference(
                    "the liveness model gave a value that is not a number".to_owned(),
                ));
            }

            for (sum, value) in averaged.iter_mut().zip(probabilities) {
                *sum += value / self.patches.len() as f32;
            }
        }

        let winner = (0..CLASSES)
            .max_by(|a, b| averaged[*a].total_cmp(&averaged[*b]))
            .unwrap_or(0);
        let live = averaged[LIVE_CLASS];
        let verdict = match (winner == LIVE_CLASS, live >= self.threshold) {
            (true, true) => LivenessVerdict::Live,
            (true, false) => LivenessVerdict::Uncertain,
            (false, _) => LivenessVerdict::Spoof,
        };

        Ok(Self::result(verdict, live))
    }
}

impl LivenessChecker for MiniFasLiveness {
    fn check(
        &self,
        input: &LivenessInput<'_>,
    ) -> Result<LivenessResult, ModelError> {
        let Some(image) = input.context else {
            tracing::info!(
                verdict = "uncertain",
                "no wide view sent: liveness cannot be checked"
            );

            return Ok(Self::result(LivenessVerdict::Uncertain, 0.0));
        };
        let faces = self.faces(image)?;
        let Some(face) = Self::largest(&faces) else {
            tracing::info!(verdict = "uncertain", "no face in the wide view");

            return Ok(Self::result(LivenessVerdict::Uncertain, 0.0));
        };
        let result = self.decide(image, face)?;

        tracing::info!(
            verdict = ?LivenessVerdict::try_from(result.verdict).unwrap_or(LivenessVerdict::Unspecified),
            faces = faces.len(),
            "liveness checked"
        );

        Ok(result)
    }
}

#[cfg(test)]
#[path = "antispoof_tests.rs"]
mod tests;
