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
use crate::onnx::verified_model_bytes;
use facepay_proto::facepay::common::v1::LivenessResult;
use facepay_proto::facepay::common::v1::LivenessVerdict;
use image::RgbImage;
use std::path::Path;
use std::sync::Arc;
use tract_onnx::prelude::DatumExt;
use tract_onnx::prelude::Framework;
use tract_onnx::prelude::InferenceModelExt;
use tract_onnx::prelude::IntoRunnable;
use tract_onnx::prelude::Tensor;
use tract_onnx::prelude::TypedRunnableModel;
use tract_onnx::prelude::tvec;

/// Side of the square input of both networks.
pub const PATCH_SIDE: usize = 80;

const CLASSES: usize = 3;

const LIVE_CLASS: usize = 1;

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
        let bytes = verified_model_bytes(path, expected_sha256)?;
        let plan = tract_onnx::onnx()
            .model_for_read(&mut &bytes[..])
            .and_then(|model| {
                model.with_input_fact(0, f32::fact([1, 3, PATCH_SIDE, PATCH_SIDE]).into())
            })
            .and_then(InferenceModelExt::into_optimized)
            .and_then(IntoRunnable::into_runnable)
            .map_err(|error| LoadError::Invalid(error.to_string()))?;
        let classifier = Self { plan };
        let probe = classifier
            .logits(&vec![128.0; 3 * PATCH_SIDE * PATCH_SIDE])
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
        let input =
            Tensor::from_shape(&[1, 3, PATCH_SIDE, PATCH_SIDE], planar).map_err(|e| failed(&e))?;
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
            let source = (destination as f32 + 0.5) * scale - 0.5;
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
        let mut planar = vec![0.0; 3 * plane];

        for row in 0..PATCH_SIDE {
            let (y0, y1, fy) = axis(row, scale_y, region_height);

            for column in 0..PATCH_SIDE {
                let (x0, x1, fx) = axis(column, scale_x, region_width);
                let pixel = |x: u32, y: u32| image.get_pixel(self.left + x, self.top + y).0;
                let (p00, p01, p10, p11) =
                    (pixel(x0, y0), pixel(x1, y0), pixel(x0, y1), pixel(x1, y1));

                for channel in 0..3 {
                    let value = f32::from(p00[channel]) * (1.0 - fx) * (1.0 - fy)
                        + f32::from(p01[channel]) * fx * (1.0 - fy)
                        + f32::from(p10[channel]) * (1.0 - fx) * fy
                        + f32::from(p11[channel]) * fx * fy;

                    planar[(2 - channel) * plane + row * PATCH_SIDE + column] = value.round();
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
            MiniFasPatch::new(2.7, Arc::new(OnnxPatchClassifier::load(v2.0, v2.1)?)),
            MiniFasPatch::new(4.0, Arc::new(OnnxPatchClassifier::load(v1se.0, v1se.1)?)),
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

        let mut canvas = RgbImage::new(image.width() * 2, image.height() * 2);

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
mod tests {
    use super::*;
    use crate::testing::crop;

    fn face(
        left: f32,
        top: f32,
        right: f32,
        bottom: f32,
    ) -> Detection {
        Detection {
            left,
            top,
            right,
            bottom,
            score: 0.9,
            landmarks: [0.0; 10],
        }
    }

    fn corners(patch: PatchBox) -> (u32, u32, u32, u32) {
        (patch.left, patch.top, patch.right, patch.bottom)
    }

    #[test]
    fn the_box_widens_around_the_centre_of_the_face() {
        let middle = face(270.0, 190.0, 369.0, 289.0);

        assert_eq!(
            corners(PatchBox::around(&middle, 640, 480, 2.7).unwrap()),
            (185, 105, 455, 375)
        );
        assert_eq!(
            corners(PatchBox::around(&middle, 640, 480, 4.0).unwrap()),
            (120, 40, 520, 440)
        );
    }

    #[test]
    fn a_box_that_sticks_out_is_moved_inside_and_a_large_one_shrinks_to_fit() {
        let at_the_edge = face(0.0, 190.0, 99.0, 289.0);
        let large = face(0.0, 0.0, 149.0, 149.0);

        assert_eq!(
            corners(PatchBox::around(&at_the_edge, 640, 480, 4.0).unwrap()),
            (0, 40, 400, 440)
        );
        assert_eq!(
            corners(PatchBox::around(&large, 200, 200, 4.0).unwrap()),
            (0, 0, 199, 199)
        );
    }

    #[test]
    fn a_face_without_area_has_no_box() {
        assert_eq!(
            PatchBox::around(&face(10.0, 10.0, 8.0, 40.0), 640, 480, 2.7),
            None
        );
    }

    #[test]
    fn sampling_lays_out_bgr_planes_of_raw_values() {
        let image = RgbImage::from_pixel(160, 120, image::Rgb([10, 20, 30]));
        let patch = PatchBox::around(&face(40.0, 30.0, 79.0, 69.0), 160, 120, 2.7).unwrap();
        let planar = patch.sample(&image);
        let plane = PATCH_SIDE * PATCH_SIDE;

        assert_eq!(planar.len(), 3 * plane);
        assert!(
            planar[..plane]
                .iter()
                .all(|value| (*value - 30.0).abs() < f32::EPSILON)
        );
        assert!(
            planar[plane..2 * plane]
                .iter()
                .all(|value| (*value - 20.0).abs() < f32::EPSILON)
        );
        assert!(
            planar[2 * plane..]
                .iter()
                .all(|value| (*value - 10.0).abs() < f32::EPSILON)
        );
    }

    #[test]
    #[allow(clippy::cast_possible_truncation, reason = "a test image of 80x80")]
    fn a_box_of_exactly_80_pixels_is_copied_pixel_for_pixel() {
        let image = RgbImage::from_fn(80, 80, |x, y| image::Rgb([(x * 3) as u8, (y * 3) as u8, 0]));
        let patch = PatchBox {
            left: 0,
            top: 0,
            right: 79,
            bottom: 79,
        };
        let planar = patch.sample(&image);
        let plane = PATCH_SIDE * PATCH_SIDE;

        assert!(
            (planar[2 * plane + 5] - 15.0).abs() < f32::EPSILON,
            "red of x = 5"
        );
        assert!(
            (planar[plane + 7 * PATCH_SIDE] - 21.0).abs() < f32::EPSILON,
            "green of y = 7"
        );
    }

    #[derive(Debug)]
    struct Faces(Result<Vec<Detection>, ()>);

    impl Detector for Faces {
        fn detect(
            &self,
            _image: &RgbImage,
        ) -> Result<Vec<Detection>, ModelError> {
            self.0
                .clone()
                .map_err(|()| ModelError::Inference("detector failed".to_owned()))
        }
    }

    /// Finds a face only in an image wider than `min_width`, as `YuNet` finds a large face only
    /// once it is made smaller.
    #[derive(Debug)]
    struct OnlyOnCanvas {
        min_width: u32,
        seen: std::sync::Mutex<Vec<u32>>,
    }

    impl Detector for OnlyOnCanvas {
        fn detect(
            &self,
            image: &RgbImage,
        ) -> Result<Vec<Detection>, ModelError> {
            self.seen.lock().unwrap().push(image.width());

            Ok(if image.width() > self.min_width {
                vec![face(130.0, 90.0, 189.0, 149.0)]
            } else {
                Vec::new()
            })
        }
    }

    #[test]
    fn a_face_too_large_for_the_detector_is_found_on_a_bigger_canvas() {
        let detector = Arc::new(OnlyOnCanvas {
            min_width: 320,
            seen: std::sync::Mutex::new(Vec::new()),
        });
        let liveness = MiniFasLiveness::new(
            Arc::clone(&detector) as Arc<dyn Detector>,
            vec![MiniFasPatch::new(2.7, fixed(Ok([0.0, 6.0, 0.0])))],
            0.8,
        )
        .unwrap();
        let result = liveness
            .check(&LivenessInput {
                aligned: &crop(1),
                context: Some(&view()),
            })
            .unwrap();

        assert_eq!(result.verdict, LivenessVerdict::Live as i32);
        assert_eq!(*detector.seen.lock().unwrap(), vec![320, 640]);
    }

    #[derive(Debug)]
    struct Fixed(Result<[f32; CLASSES], ()>, std::sync::atomic::AtomicUsize);

    impl PatchClassifier for Fixed {
        fn logits(
            &self,
            planar: &[f32],
        ) -> Result<[f32; CLASSES], ModelError> {
            assert_eq!(planar.len(), 3 * PATCH_SIDE * PATCH_SIDE);
            self.1.fetch_add(1, std::sync::atomic::Ordering::SeqCst);

            self.0
                .map_err(|()| ModelError::Inference("model failed".to_owned()))
        }
    }

    fn fixed(logits: Result<[f32; CLASSES], ()>) -> Arc<Fixed> {
        Arc::new(Fixed(logits, std::sync::atomic::AtomicUsize::new(0)))
    }

    fn check(
        faces: Result<Vec<Detection>, ()>,
        logits: [Result<[f32; CLASSES], ()>; 2],
        context: Option<&RgbImage>,
    ) -> Result<LivenessResult, ModelError> {
        let liveness = MiniFasLiveness::new(
            Arc::new(Faces(faces)),
            vec![
                MiniFasPatch::new(2.7, fixed(logits[0])),
                MiniFasPatch::new(4.0, fixed(logits[1])),
            ],
            0.8,
        )
        .unwrap();

        liveness.check(&LivenessInput {
            aligned: &crop(1),
            context,
        })
    }

    fn view() -> RgbImage {
        RgbImage::from_pixel(320, 240, image::Rgb([100, 100, 100]))
    }

    #[allow(
        clippy::unnecessary_wraps,
        reason = "the shape the scripted detector answers with"
    )]
    fn one_face() -> Result<Vec<Detection>, ()> {
        Ok(vec![face(130.0, 90.0, 189.0, 149.0)])
    }

    #[test]
    fn both_networks_sure_of_a_live_face_make_it_live() {
        let result = check(
            one_face(),
            [Ok([0.0, 6.0, 0.0]), Ok([0.0, 5.0, 0.0])],
            Some(&view()),
        )
        .unwrap();

        assert_eq!(result.verdict, LivenessVerdict::Live as i32);
        assert!(result.score > 0.8);
        assert_eq!(result.model_id, "minifasnet");
    }

    #[test]
    fn a_live_winner_below_the_threshold_is_uncertain_and_another_winner_is_a_spoof() {
        let unsure = check(
            one_face(),
            [Ok([0.0, 1.0, 0.0]), Ok([0.0, 1.0, 0.0])],
            Some(&view()),
        )
        .unwrap();
        let spoof = check(
            one_face(),
            [Ok([5.0, 0.0, 0.0]), Ok([0.0, 1.0, 0.0])],
            Some(&view()),
        )
        .unwrap();

        assert_eq!(unsure.verdict, LivenessVerdict::Uncertain as i32);
        assert_eq!(spoof.verdict, LivenessVerdict::Spoof as i32);
    }

    #[test]
    fn no_wide_view_or_no_face_in_it_is_uncertain() {
        let live = [Ok([0.0, 9.0, 0.0]), Ok([0.0, 9.0, 0.0])];

        for result in [
            check(one_face(), live, None).unwrap(),
            check(Ok(Vec::new()), live, Some(&view())).unwrap(),
        ] {
            assert_eq!(result.verdict, LivenessVerdict::Uncertain as i32);
            assert!(result.score.abs() < f32::EPSILON);
        }
    }

    #[test]
    fn a_failing_detector_or_network_is_an_error_never_a_verdict() {
        let live = [Ok([0.0, 9.0, 0.0]), Ok([0.0, 9.0, 0.0])];

        assert!(check(Err(()), live, Some(&view())).is_err());
        assert!(check(one_face(), [Ok([0.0, 9.0, 0.0]), Err(())], Some(&view())).is_err());
        assert!(
            check(
                one_face(),
                [Ok([0.0, f32::NAN, 0.0]), Ok([0.0, 9.0, 0.0])],
                Some(&view())
            )
            .is_err()
        );
    }

    #[test]
    fn the_largest_face_is_the_customer() {
        let faces = [
            face(0.0, 0.0, 30.0, 30.0),
            face(50.0, 50.0, 150.0, 150.0),
            face(200.0, 0.0, 240.0, 40.0),
        ];

        assert!((MiniFasLiveness::largest(&faces).unwrap().left - 50.0).abs() < f32::EPSILON);
        assert!(MiniFasLiveness::largest(&[]).is_none());
    }

    #[test]
    fn a_threshold_outside_zero_to_one_or_no_network_is_refused() {
        let detector: Arc<dyn Detector> = Arc::new(Faces(one_face()));

        for threshold in [
            0.0,
            1.0,
            -0.5,
            1.0001,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ] {
            let patches = vec![MiniFasPatch::new(
                2.7,
                fixed(Ok([0.0; CLASSES])) as Arc<dyn PatchClassifier>,
            )];

            assert!(MiniFasLiveness::new(Arc::clone(&detector), patches, threshold).is_err());
        }

        assert!(MiniFasLiveness::new(detector, Vec::new(), 0.8).is_err());
    }

    #[test]
    fn exact_threshold_boundary_is_live_and_one_ulp_above_is_uncertain() {
        facepay_platform::testing::TestLogging::install(env!("CARGO_CRATE_NAME"));

        let logits = [0.0, 2.0, 0.0];
        let exact = MiniFasLiveness::softmax(logits)[LIVE_CLASS];
        let above = f32::from_bits(exact.to_bits() + 1);
        let detector: Arc<dyn Detector> = Arc::new(Faces(one_face()));
        let at_limit = MiniFasLiveness::new(
            Arc::clone(&detector),
            vec![MiniFasPatch::new(2.7, fixed(Ok(logits)))],
            exact,
        )
        .unwrap();
        let just_below = MiniFasLiveness::new(
            detector,
            vec![MiniFasPatch::new(2.7, fixed(Ok(logits)))],
            above,
        )
        .unwrap();
        let view = view();
        let aligned = crop(1);
        let input = LivenessInput {
            aligned: &aligned,
            context: Some(&view),
        };
        let pass = at_limit.check(&input).unwrap();
        let fail = just_below.check(&input).unwrap();

        assert_eq!(pass.verdict, LivenessVerdict::Live as i32);
        assert!((pass.score - exact).abs() < f32::EPSILON);
        assert_eq!(fail.verdict, LivenessVerdict::Uncertain as i32);
        assert!((fail.score - exact).abs() < f32::EPSILON);
    }

    #[test]
    fn non_finite_logits_always_return_model_error() {
        facepay_platform::testing::TestLogging::install(env!("CARGO_CRATE_NAME"));

        let view = view();

        for bad in [
            [f32::NAN, 0.0, 0.0],
            [0.0, f32::NAN, 0.0],
            [0.0, 0.0, f32::NAN],
            [0.0, f32::INFINITY, 0.0],
            [f32::NEG_INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY],
        ] {
            let err = check(one_face(), [Ok(bad), Ok([0.0, 6.0, 0.0])], Some(&view));

            assert!(matches!(err, Err(ModelError::Inference(_))), "{bad:?}");
        }
    }

    #[test]
    fn tie_between_live_class_and_class_two_is_spoof() {
        facepay_platform::testing::TestLogging::install(env!("CARGO_CRATE_NAME"));

        let detector: Arc<dyn Detector> = Arc::new(Faces(one_face()));
        let liveness = MiniFasLiveness::new(
            detector,
            vec![MiniFasPatch::new(2.7, fixed(Ok([0.0, 5.0, 5.0])))],
            0.4,
        )
        .unwrap();
        let view = view();
        let aligned = crop(1);
        let result = liveness
            .check(&LivenessInput {
                aligned: &aligned,
                context: Some(&view),
            })
            .unwrap();

        assert_eq!(result.verdict, LivenessVerdict::Spoof as i32);
    }

    #[derive(Debug)]
    struct OutOfBoundsOnCanvas;

    impl Detector for OutOfBoundsOnCanvas {
        fn detect(
            &self,
            image: &RgbImage,
        ) -> Result<Vec<Detection>, ModelError> {
            Ok(if image.width() > 320 {
                vec![face(400.0, 10.0, 480.0, 90.0)]
            } else {
                Vec::new()
            })
        }
    }

    #[test]
    fn canvas_fallback_ignores_faces_outside_original_view_bounds() {
        facepay_platform::testing::TestLogging::install(env!("CARGO_CRATE_NAME"));

        let liveness = MiniFasLiveness::new(
            Arc::new(OutOfBoundsOnCanvas),
            vec![MiniFasPatch::new(2.7, fixed(Ok([0.0, 9.0, 0.0])))],
            0.8,
        )
        .unwrap();
        let view = view();
        let aligned = crop(1);
        let result = liveness
            .check(&LivenessInput {
                aligned: &aligned,
                context: Some(&view),
            })
            .unwrap();

        assert_eq!(result.verdict, LivenessVerdict::Uncertain as i32);
        assert!(result.score.abs() < f32::EPSILON);
    }
}
