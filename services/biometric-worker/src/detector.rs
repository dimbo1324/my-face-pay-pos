use crate::Detection;
use crate::Detector;
use crate::LoadError;
use crate::ModelError;
use crate::onnx::verified_model_bytes;
use image::RgbImage;
use image::imageops::FilterType;
use std::path::Path;
use std::sync::Arc;
use tract_onnx::prelude::DatumExt;
use tract_onnx::prelude::Framework;
use tract_onnx::prelude::InferenceModelExt;
use tract_onnx::prelude::IntoRunnable;
use tract_onnx::prelude::Tensor;
use tract_onnx::prelude::TypedRunnableModel;
use tract_onnx::prelude::tvec;

/// `YuNet` 2023mar takes a fixed square input.
const INPUT: usize = 640;

const STRIDES: [usize; 3] = [8, 16, 32];

/// Score and overlap limits of the detector; they come from configuration.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DetectorThresholds {
    pub score: f32,
    pub nms: f32,
}

/// Maps between a photo and the square detector input it is scaled into (top-left, aspect
/// kept).
#[derive(Debug, Clone, Copy)]
struct Letterbox {
    scale: f32,
    scaled_width: usize,
    scaled_height: usize,
}

impl Letterbox {
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    fn new(
        width: u32,
        height: u32,
    ) -> Self {
        let scale = (INPUT as f32 / width as f32).min(INPUT as f32 / height as f32);
        let scaled = |side: u32| ((side as f32 * scale) as usize).clamp(1, INPUT);

        Self {
            scale,
            scaled_width: scaled(width),
            scaled_height: scaled(height),
        }
    }
}

/// The four raw heads of one stride, flat.
struct StrideHeads {
    stride: usize,
    cls: Vec<f32>,
    obj: Vec<f32>,
    bbox: Vec<f32>,
    kps: Vec<f32>,
}

/// Decodes the raw heads of `YuNet` 2023mar the way `OpenCV` `FaceDetectorYN` does: score =
/// sqrt(cls * obj), box centre = (cell + offset) * stride, size = exp(value) * stride,
/// landmarks = (cell + offset) * stride; then non-maximum suppression. Ported from the
/// terminal's `YuNetDecoder.kt`; pure arithmetic.
#[derive(Debug, Clone, Copy)]
struct YuNetDecoder {
    thresholds: DetectorThresholds,
}

impl YuNetDecoder {
    #[allow(clippy::cast_precision_loss)]
    fn decode(
        self,
        heads: &[StrideHeads],
    ) -> Result<Vec<Detection>, ModelError> {
        let mut found = Vec::new();

        for head in heads {
            let columns = INPUT / head.stride;
            let cells = columns * columns;

            if head.cls.len() != cells
                || head.obj.len() != cells
                || head.bbox.len() != cells * 4
                || head.kps.len() != cells * 10
            {
                return Err(ModelError::Inference(format!(
                    "unexpected detector head size for stride {}",
                    head.stride
                )));
            }

            let stride = head.stride as f32;

            for cell in 0..cells {
                let score =
                    (head.cls[cell].clamp(0.0, 1.0) * head.obj[cell].clamp(0.0, 1.0)).sqrt();

                if score.is_nan() || score < self.thresholds.score {
                    continue;
                }

                let (row, column) = ((cell / columns) as f32, (cell % columns) as f32);
                let bbox = &head.bbox[cell * 4..cell * 4 + 4];
                let centre_x = (column + bbox[0]) * stride;
                let centre_y = (row + bbox[1]) * stride;
                let width = bbox[2].exp() * stride;
                let height = bbox[3].exp() * stride;
                let mut landmarks = [0_f32; 10];

                for (index, landmark) in landmarks.iter_mut().enumerate() {
                    let offset = head.kps[cell * 10 + index];

                    *landmark = if index % 2 == 0 {
                        (offset + column) * stride
                    } else {
                        (offset + row) * stride
                    };
                }

                let detection = Detection {
                    left: centre_x - width / 2.0,
                    top: centre_y - height / 2.0,
                    right: centre_x + width / 2.0,
                    bottom: centre_y + height / 2.0,
                    score,
                    landmarks,
                };

                if detection.width() > 0.0
                    && detection.height() > 0.0
                    && [
                        detection.left,
                        detection.top,
                        detection.right,
                        detection.bottom,
                    ]
                    .iter()
                    .chain(&detection.landmarks)
                    .all(|value| value.is_finite())
                {
                    found.push(detection);
                }
            }
        }

        Ok(self.suppress(found))
    }

    fn suppress(
        self,
        mut faces: Vec<Detection>,
    ) -> Vec<Detection> {
        faces.sort_by(|first, second| second.score.total_cmp(&first.score));

        let mut kept: Vec<Detection> = Vec::new();

        for face in faces {
            if kept
                .iter()
                .all(|other| Self::overlap(other, &face) <= self.thresholds.nms)
            {
                kept.push(face);
            }
        }

        kept
    }

    fn overlap(
        first: &Detection,
        second: &Detection,
    ) -> f32 {
        let width = first.right.min(second.right) - first.left.max(second.left);
        let height = first.bottom.min(second.bottom) - first.top.max(second.top);

        if width <= 0.0 || height <= 0.0 {
            return 0.0;
        }

        let intersection = width * height;
        let union =
            first.width() * first.height() + second.width() * second.height() - intersection;

        if union > 0.0 {
            intersection / union
        } else {
            0.0
        }
    }
}

/// Where each head sits in the model's output list.
#[derive(Debug, Clone, Copy)]
struct HeadSlots {
    stride: usize,
    cls: usize,
    obj: usize,
    bbox: usize,
    kps: usize,
}

/// `YuNet` 2023mar from the `OpenCV` Zoo on `tract`. The input is the photo scaled into a
/// 640×640 canvas at the top-left, as BGR planes of raw 0..255 values.
pub struct YuNetDetector {
    plan: Arc<TypedRunnableModel>,
    slots: Vec<HeadSlots>,
    decoder: YuNetDecoder,
}

impl std::fmt::Debug for YuNetDetector {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter
            .debug_struct("YuNetDetector")
            .field("thresholds", &self.decoder.thresholds)
            .finish_non_exhaustive()
    }
}

impl YuNetDetector {
    /// Loads the weights only if their SHA-256 equals `expected_sha256`, then runs one probe
    /// inference to prove the model has the twelve heads this decoder understands.
    ///
    /// # Errors
    ///
    /// Fails when the file is unreadable, its checksum differs, the graph cannot be
    /// prepared, or its outputs are not the expected heads.
    #[tracing::instrument(skip_all)]
    pub fn load(
        path: &Path,
        expected_sha256: &str,
        thresholds: DetectorThresholds,
    ) -> Result<Self, LoadError> {
        if !(0.0..=1.0).contains(&thresholds.score) || !(0.0..=1.0).contains(&thresholds.nms) {
            return Err(LoadError::Invalid(
                "detector thresholds must lie within 0..1".to_owned(),
            ));
        }

        let bytes = verified_model_bytes(path, expected_sha256)?;
        let invalid = |error: &dyn std::fmt::Display| LoadError::Invalid(error.to_string());
        let plan = tract_onnx::onnx()
            .model_for_read(&mut &bytes[..])
            .and_then(|model| model.with_input_fact(0, f32::fact([1, 3, INPUT, INPUT]).into()))
            .and_then(InferenceModelExt::into_optimized)
            .and_then(IntoRunnable::into_runnable)
            .map_err(|error| invalid(&error))?;
        let slots = Self::slots(&plan)?;
        let detector = Self {
            plan,
            slots,
            decoder: YuNetDecoder { thresholds },
        };

        detector
            .infer(&vec![0.0; 3 * INPUT * INPUT])
            .map_err(|error| invalid(&error))?;

        tracing::info!("face detector loaded");

        Ok(detector)
    }

    fn slots(plan: &TypedRunnableModel) -> Result<Vec<HeadSlots>, LoadError> {
        let model = plan.model();
        let outlets = model
            .output_outlets()
            .map_err(|error| LoadError::Invalid(error.to_string()))?;
        let names: Vec<String> = outlets
            .iter()
            .map(|outlet| {
                model
                    .outlet_label(*outlet)
                    .map_or_else(|| model.node(outlet.node).name.clone(), ToOwned::to_owned)
            })
            .collect();
        let find = |kind: &str, stride: usize| {
            let wanted = format!("{kind}_{stride}");

            names
                .iter()
                .position(|name| *name == wanted)
                .ok_or_else(|| LoadError::Invalid(format!("detector output {wanted} is missing")))
        };

        STRIDES
            .iter()
            .map(|&stride| {
                Ok(HeadSlots {
                    stride,
                    cls: find("cls", stride)?,
                    obj: find("obj", stride)?,
                    bbox: find("bbox", stride)?,
                    kps: find("kps", stride)?,
                })
            })
            .collect()
    }

    fn infer(
        &self,
        planes: &[f32],
    ) -> Result<Vec<Detection>, ModelError> {
        let failed = |error: &dyn std::fmt::Display| ModelError::Inference(error.to_string());
        let input = Tensor::from_shape(&[1, 3, INPUT, INPUT], planes).map_err(|e| failed(&e))?;
        let outputs = self.plan.run(tvec!(input.into())).map_err(|e| failed(&e))?;
        let flat = |slot: usize| -> Result<Vec<f32>, ModelError> {
            let view = outputs[slot]
                .to_plain_array_view::<f32>()
                .map_err(|e| failed(&e))?;

            Ok(view.iter().copied().collect())
        };
        let heads = self
            .slots
            .iter()
            .map(|slot| {
                Ok(StrideHeads {
                    stride: slot.stride,
                    cls: flat(slot.cls)?,
                    obj: flat(slot.obj)?,
                    bbox: flat(slot.bbox)?,
                    kps: flat(slot.kps)?,
                })
            })
            .collect::<Result<Vec<_>, ModelError>>()?;

        self.decoder.decode(&heads)
    }

    fn preprocess(image: &RgbImage) -> (Vec<f32>, Letterbox) {
        let letterbox = Letterbox::new(image.width(), image.height());
        let scaled = image::imageops::resize(
            image,
            u32::try_from(letterbox.scaled_width).unwrap_or(1),
            u32::try_from(letterbox.scaled_height).unwrap_or(1),
            FilterType::Triangle,
        );
        let plane = INPUT * INPUT;
        let mut planes = vec![0_f32; 3 * plane];

        for (x, y, pixel) in scaled.enumerate_pixels() {
            let index = y as usize * INPUT + x as usize;

            planes[index] = f32::from(pixel[2]);
            planes[plane + index] = f32::from(pixel[1]);
            planes[2 * plane + index] = f32::from(pixel[0]);
        }

        (planes, letterbox)
    }
}

impl Detector for YuNetDetector {
    fn detect(
        &self,
        image: &RgbImage,
    ) -> Result<Vec<Detection>, ModelError> {
        #[allow(clippy::cast_precision_loss)]
        let (width, height) = (image.width() as f32, image.height() as f32);
        let (planes, letterbox) = Self::preprocess(image);
        let mut faces = self.infer(&planes)?;

        for face in &mut faces {
            face.left = (face.left / letterbox.scale).max(0.0);
            face.top = (face.top / letterbox.scale).max(0.0);
            face.right = (face.right / letterbox.scale).min(width);
            face.bottom = (face.bottom / letterbox.scale).min(height);

            for value in &mut face.landmarks {
                *value /= letterbox.scale;
            }
        }

        faces.retain(|face| face.width() > 0.0 && face.height() > 0.0);

        Ok(faces)
    }
}
