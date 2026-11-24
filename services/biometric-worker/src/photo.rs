use crate::Detection;
use crate::Detector;
use crate::FaceNormalizer;
use crate::NormalizeError;
use crate::NormalizedFace;
use crate::align::FaceAligner;
use crate::align::SIDE;
use facepay_proto::facepay::biometrics::v1::FaceSelection;
use facepay_proto::facepay::biometrics::v1::PhotoFormat;
use facepay_proto::facepay::biometrics::v1::PhotoRefusal;
use facepay_proto::facepay::common::v1::FaceCrop;
use facepay_proto::facepay::common::v1::QualityReport;
use facepay_proto::facepay::common::v1::face_crop::PixelFormat;
use image::ImageDecoder;
use image::ImageFormat;
use image::ImageReader;
use image::Limits;
use image::RgbImage;
use std::io::Cursor;
use std::sync::Arc;

/// No side of an accepted photo may exceed this, whatever the pixel limit says.
const MAX_SIDE: u32 = 16_384;

/// Bytes a decoder may allocate per pixel in the worst case (16-bit RGBA).
const BYTES_PER_PIXEL: u64 = 8;

/// What a photo must satisfy before any model runs on it. They come from configuration.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PhotoLimits {
    /// Largest accepted file, in bytes.
    pub max_bytes: usize,
    /// Largest accepted `width * height`; guards against decompression bombs.
    pub max_pixels: u64,
    /// Shortest side of the face box, in pixels, below which the face is too small.
    pub min_face_side: f32,
}

/// Decodes a JPEG or PNG, finds the faces, picks the one the caller asked for and aligns it
/// to a 112×112 crop. Everything is in memory and dropped before it returns.
pub struct PhotoNormalizer {
    detector: Arc<dyn Detector>,
    limits: PhotoLimits,
}

impl std::fmt::Debug for PhotoNormalizer {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter
            .debug_struct("PhotoNormalizer")
            .field("limits", &self.limits)
            .finish_non_exhaustive()
    }
}

impl PhotoNormalizer {
    pub fn new(
        detector: Arc<dyn Detector>,
        limits: PhotoLimits,
    ) -> Self {
        Self { detector, limits }
    }

    fn refused(
        reason: PhotoRefusal,
        faces_found: u32,
    ) -> NormalizeError {
        tracing::info!(reason = ?reason, faces_found, "photo refused");

        NormalizeError::Refused {
            reason,
            faces_found,
        }
    }

    /// Decodes under the limits. Any decoding problem is a refusal of the image, never a
    /// server error: the bytes came from outside.
    fn decode(
        &self,
        photo: &[u8],
        format: PhotoFormat,
    ) -> Result<RgbImage, NormalizeError> {
        let invalid = |what: &str| {
            tracing::info!(reason = what, "photo cannot be used");

            Self::refused(PhotoRefusal::ImageInvalid, 0)
        };
        let format = match format {
            PhotoFormat::Jpeg => ImageFormat::Jpeg,
            PhotoFormat::Png => ImageFormat::Png,
            PhotoFormat::Unspecified => return Err(invalid("format not declared")),
        };

        if photo.is_empty() || photo.len() > self.limits.max_bytes {
            return Err(invalid("size out of bounds"));
        }

        let mut limits = Limits::default();

        limits.max_image_width = Some(MAX_SIDE);
        limits.max_image_height = Some(MAX_SIDE);
        limits.max_alloc = Some(
            self.limits
                .max_pixels
                .saturating_mul(BYTES_PER_PIXEL)
                .saturating_add(photo.len() as u64),
        );

        let mut reader = ImageReader::with_format(Cursor::new(photo), format);

        reader.limits(limits);

        let mut decoder = reader
            .into_decoder()
            .map_err(|_| invalid("undecodable header"))?;
        let (width, height) = decoder.dimensions();

        if u64::from(width) * u64::from(height) > self.limits.max_pixels {
            return Err(invalid("too many pixels"));
        }

        let orientation = decoder.orientation().unwrap_or_else(|_| {
            tracing::debug!("orientation metadata unreadable; the photo is used as is");

            image::metadata::Orientation::NoTransforms
        });
        let mut picture =
            image::DynamicImage::from_decoder(decoder).map_err(|_| invalid("undecodable data"))?;

        picture.apply_orientation(orientation);

        Ok(picture.into_rgb8())
    }

    fn choose(
        faces: Vec<Detection>,
        selection: FaceSelection,
    ) -> Result<Detection, NormalizeError> {
        let found = u32::try_from(faces.len()).unwrap_or(u32::MAX);

        match (selection, faces.len()) {
            (_, 0) => Err(Self::refused(PhotoRefusal::NoFace, found)),
            (FaceSelection::Largest, _) => faces
                .into_iter()
                .max_by(|first, second| {
                    (first.width() * first.height()).total_cmp(&(second.width() * second.height()))
                })
                .ok_or_else(|| Self::refused(PhotoRefusal::NoFace, found)),
            (_, 1) => faces
                .into_iter()
                .next()
                .ok_or_else(|| Self::refused(PhotoRefusal::NoFace, found)),
            _ => Err(Self::refused(PhotoRefusal::SeveralFaces, found)),
        }
    }

    /// Variance of the 3×3 Laplacian of the grey 112×112 crop; larger is sharper. The terminal's
    /// `ImageUtils.calculateSharpnessScore` first scales its crop to 128 pixels wide without
    /// filtering, so its values are close to these but not equal.
    #[allow(clippy::cast_precision_loss)]
    fn sharpness(crop: &RgbImage) -> f32 {
        let (width, height) = (crop.width() as usize, crop.height() as usize);
        let grey: Vec<f32> = crop
            .pixels()
            .map(|pixel| {
                0.299 * f32::from(pixel[0])
                    + 0.587 * f32::from(pixel[1])
                    + 0.114 * f32::from(pixel[2])
            })
            .collect();
        let (mut sum, mut squares, mut count) = (0.0_f64, 0.0_f64, 0_u32);

        for y in 1..height.saturating_sub(1) {
            for x in 1..width.saturating_sub(1) {
                let index = y * width + x;
                let laplacian = f64::from(
                    grey[index - 1] + grey[index + 1] + grey[index - width] + grey[index + width]
                        - 4.0 * grey[index],
                );

                sum += laplacian;
                squares += laplacian * laplacian;
                count += 1;
            }
        }

        if count == 0 {
            return 0.0;
        }

        let mean = sum / f64::from(count);

        #[allow(clippy::cast_possible_truncation)]
        let variance = (squares / f64::from(count) - mean * mean) as f32;

        variance.max(0.0)
    }
}

impl FaceNormalizer for PhotoNormalizer {
    #[tracing::instrument(skip_all, fields(photo_bytes = photo.len(), format = ?format, selection = ?selection))]
    fn normalize(
        &self,
        photo: &[u8],
        format: PhotoFormat,
        selection: FaceSelection,
    ) -> Result<NormalizedFace, NormalizeError> {
        let image = self.decode(photo, format)?;
        let faces = self.detector.detect(&image)?;
        let faces_found = u32::try_from(faces.len()).unwrap_or(u32::MAX);
        let face = Self::choose(faces, selection)?;

        if face.width().min(face.height()) < self.limits.min_face_side {
            return Err(Self::refused(PhotoRefusal::Quality, faces_found));
        }

        let crop = FaceAligner::align(&image, &face.landmarks)
            .ok_or_else(|| Self::refused(PhotoRefusal::Quality, faces_found))?;

        debug_assert_eq!((crop.width(), crop.height()), (SIDE, SIDE));

        #[allow(clippy::cast_precision_loss)]
        let width_ratio = (face.width() / image.width() as f32).clamp(0.0, 1.0);
        let quality = QualityReport {
            face_confidence: face.score,
            sharpness: Self::sharpness(&crop),
            yaw: 0.0,
            pitch: 0.0,
            roll: 0.0,
            face_width_ratio: width_ratio,
        };

        tracing::info!(
            faces_found,
            face_confidence = quality.face_confidence,
            sharpness = quality.sharpness,
            "face aligned"
        );

        Ok(NormalizedFace {
            crop: FaceCrop {
                format: PixelFormat::Rgb24 as i32,
                width: SIDE,
                height: SIDE,
                data: crop.into_raw(),
            },
            quality,
            faces_found,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ModelError;
    use facepay_platform::testing::TestLogging;
    use std::sync::atomic::AtomicUsize;
    use std::sync::atomic::Ordering;

    struct ScriptedDetector {
        result: Result<Vec<Detection>, ()>,
        calls: AtomicUsize,
    }

    impl ScriptedDetector {
        fn returning(faces: Vec<Detection>) -> Arc<Self> {
            Arc::new(Self {
                result: Ok(faces),
                calls: AtomicUsize::new(0),
            })
        }

        fn failing() -> Arc<Self> {
            Arc::new(Self {
                result: Err(()),
                calls: AtomicUsize::new(0),
            })
        }

        fn calls(&self) -> usize {
            self.calls.load(Ordering::SeqCst)
        }
    }

    impl Detector for ScriptedDetector {
        fn detect(
            &self,
            _image: &RgbImage,
        ) -> Result<Vec<Detection>, ModelError> {
            self.calls.fetch_add(1, Ordering::SeqCst);

            self.result
                .clone()
                .map_err(|()| ModelError::Inference("detector failed".to_owned()))
        }
    }

    fn face(
        left: f32,
        top: f32,
        side: f32,
        score: f32,
    ) -> Detection {
        Detection {
            left,
            top,
            right: left + side,
            bottom: top + side,
            score,
            landmarks: [
                left + side * 0.30,
                top + side * 0.35,
                left + side * 0.70,
                top + side * 0.35,
                left + side * 0.50,
                top + side * 0.55,
                left + side * 0.35,
                top + side * 0.75,
                left + side * 0.65,
                top + side * 0.75,
            ],
        }
    }

    fn encode(
        width: u32,
        height: u32,
        format: ImageFormat,
    ) -> Vec<u8> {
        let picture = RgbImage::from_fn(width, height, |x, y| {
            let level = u8::try_from((x.wrapping_mul(17) ^ y.wrapping_mul(31)) & 0xff).unwrap_or(0);

            image::Rgb([level, level.wrapping_add(40), level.wrapping_add(80)])
        });
        let mut bytes = Vec::new();

        picture
            .write_to(&mut Cursor::new(&mut bytes), format)
            .unwrap();

        bytes
    }

    fn default_limits() -> PhotoLimits {
        PhotoLimits {
            max_bytes: 512 * 1024,
            max_pixels: 1_000_000,
            min_face_side: 40.0,
        }
    }

    #[test]
    fn valid_jpeg_and_png_with_one_face_produce_an_aligned_crop_and_quality_report() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        for (format, image_format) in [
            (PhotoFormat::Jpeg, ImageFormat::Jpeg),
            (PhotoFormat::Png, ImageFormat::Png),
        ] {
            let detector = ScriptedDetector::returning(vec![face(40.0, 40.0, 80.0, 0.92)]);
            let normalizer = PhotoNormalizer::new(detector, default_limits());
            let photo = encode(200, 200, image_format);
            let face = normalizer
                .normalize(&photo, format, FaceSelection::ExactlyOne)
                .unwrap();

            assert_eq!(face.faces_found, 1);
            assert_eq!(face.crop.width, SIDE);
            assert_eq!(face.crop.height, SIDE);
            assert_eq!(face.crop.format, PixelFormat::Rgb24 as i32);
            assert_eq!(face.crop.data.len(), (SIDE * SIDE * 3) as usize);
            assert!((face.quality.face_confidence - 0.92).abs() < 1e-6);
            assert!(face.quality.sharpness > 0.0);
            assert!((face.quality.face_width_ratio - 0.4).abs() < 1e-5);
        }
    }

    #[test]
    fn unspecified_format_empty_data_and_oversized_bytes_are_refused_before_detection() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let detector = ScriptedDetector::returning(vec![face(40.0, 40.0, 80.0, 0.9)]);
        let normalizer = PhotoNormalizer::new(
            Arc::clone(&detector) as Arc<dyn Detector>,
            PhotoLimits {
                max_bytes: 16,
                ..default_limits()
            },
        );
        let photo = encode(64, 64, ImageFormat::Jpeg);

        for (bytes, format) in [
            (photo.as_slice(), PhotoFormat::Unspecified),
            (&[][..], PhotoFormat::Jpeg),
            (&[][..], PhotoFormat::Png),
            (photo.as_slice(), PhotoFormat::Jpeg),
        ] {
            assert!(matches!(
                normalizer.normalize(bytes, format, FaceSelection::ExactlyOne),
                Err(NormalizeError::Refused {
                    reason: PhotoRefusal::ImageInvalid,
                    faces_found: 0,
                })
            ));
        }

        assert_eq!(detector.calls(), 0);
    }

    #[test]
    fn truncated_jpeg_wrong_format_and_garbage_bytes_are_refused_as_image_invalid() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let detector = ScriptedDetector::returning(vec![face(40.0, 40.0, 80.0, 0.9)]);
        let normalizer =
            PhotoNormalizer::new(Arc::clone(&detector) as Arc<dyn Detector>, default_limits());
        let jpeg_bytes = encode(120, 120, ImageFormat::Jpeg);
        let png_bytes = encode(120, 120, ImageFormat::Png);
        let truncated_jpeg_header = &jpeg_bytes[..16.min(jpeg_bytes.len())];
        let truncated_png = &png_bytes[..png_bytes.len() / 2];

        for (bytes, format) in [
            (truncated_jpeg_header, PhotoFormat::Jpeg),
            (truncated_png, PhotoFormat::Png),
            (png_bytes.as_slice(), PhotoFormat::Jpeg),
            (jpeg_bytes.as_slice(), PhotoFormat::Png),
            (&[0xff, 0xd8, 0x00, 0x01][..], PhotoFormat::Jpeg),
        ] {
            assert!(matches!(
                normalizer.normalize(bytes, format, FaceSelection::ExactlyOne),
                Err(NormalizeError::Refused {
                    reason: PhotoRefusal::ImageInvalid,
                    faces_found: 0,
                })
            ));
        }

        assert_eq!(detector.calls(), 0);
    }

    #[test]
    fn photo_exceeding_max_pixels_is_refused_and_exact_boundary_is_accepted() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let photo = encode(100, 100, ImageFormat::Png);
        let too_many_detector = ScriptedDetector::returning(vec![face(10.0, 10.0, 50.0, 0.9)]);
        let strict = PhotoNormalizer::new(
            Arc::clone(&too_many_detector) as Arc<dyn Detector>,
            PhotoLimits {
                max_pixels: 9_999,
                ..default_limits()
            },
        );

        assert!(matches!(
            strict.normalize(&photo, PhotoFormat::Png, FaceSelection::ExactlyOne),
            Err(NormalizeError::Refused {
                reason: PhotoRefusal::ImageInvalid,
                faces_found: 0,
            })
        ));
        assert_eq!(too_many_detector.calls(), 0);

        let exact = PhotoNormalizer::new(
            ScriptedDetector::returning(vec![face(10.0, 10.0, 50.0, 0.9)]),
            PhotoLimits {
                max_pixels: 10_000,
                ..default_limits()
            },
        );

        assert!(
            exact
                .normalize(&photo, PhotoFormat::Png, FaceSelection::ExactlyOne)
                .is_ok()
        );

        let mut bomb = Vec::new();

        RgbImage::from_pixel(500, 500, image::Rgb([0, 0, 0]))
            .write_to(&mut Cursor::new(&mut bomb), ImageFormat::Png)
            .unwrap();

        assert!(matches!(
            exact.normalize(&bomb, PhotoFormat::Png, FaceSelection::ExactlyOne),
            Err(NormalizeError::Refused {
                reason: PhotoRefusal::ImageInvalid,
                faces_found: 0,
            })
        ));
    }

    #[test]
    fn zero_faces_are_refused_for_every_selection_mode() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let normalizer =
            PhotoNormalizer::new(ScriptedDetector::returning(Vec::new()), default_limits());
        let photo = encode(120, 120, ImageFormat::Jpeg);

        for selection in [
            FaceSelection::ExactlyOne,
            FaceSelection::Largest,
            FaceSelection::Unspecified,
        ] {
            assert!(matches!(
                normalizer.normalize(&photo, PhotoFormat::Jpeg, selection),
                Err(NormalizeError::Refused {
                    reason: PhotoRefusal::NoFace,
                    faces_found: 0,
                })
            ));
        }
    }

    #[test]
    fn multiple_faces_refuse_in_exactly_one_and_unspecified_but_pick_largest() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let small = face(10.0, 10.0, 45.0, 0.99);
        let large = face(80.0, 80.0, 90.0, 0.85);
        let normalizer = PhotoNormalizer::new(
            ScriptedDetector::returning(vec![small, large]),
            default_limits(),
        );
        let photo = encode(200, 200, ImageFormat::Jpeg);

        for selection in [FaceSelection::ExactlyOne, FaceSelection::Unspecified] {
            assert!(matches!(
                normalizer.normalize(&photo, PhotoFormat::Jpeg, selection),
                Err(NormalizeError::Refused {
                    reason: PhotoRefusal::SeveralFaces,
                    faces_found: 2,
                })
            ));
        }

        let picked = normalizer
            .normalize(&photo, PhotoFormat::Jpeg, FaceSelection::Largest)
            .unwrap();

        assert_eq!(picked.faces_found, 2);
        assert!((picked.quality.face_confidence - 0.85).abs() < 1e-6);
    }

    #[test]
    fn face_smaller_than_min_face_side_is_refused_and_exact_boundary_is_accepted() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let photo = encode(200, 200, ImageFormat::Jpeg);
        let narrow = Detection {
            right: 49.9,
            bottom: 60.0,
            ..face(10.0, 10.0, 50.0, 0.9)
        };
        let short = Detection {
            right: 60.0,
            bottom: 49.9,
            ..face(10.0, 10.0, 50.0, 0.9)
        };

        for too_small in [narrow, short] {
            let normalizer = PhotoNormalizer::new(
                ScriptedDetector::returning(vec![too_small]),
                default_limits(),
            );

            assert!(matches!(
                normalizer.normalize(&photo, PhotoFormat::Jpeg, FaceSelection::ExactlyOne),
                Err(NormalizeError::Refused {
                    reason: PhotoRefusal::Quality,
                    faces_found: 1,
                })
            ));
        }

        let exact = PhotoNormalizer::new(
            ScriptedDetector::returning(vec![face(10.0, 10.0, 40.0, 0.9)]),
            default_limits(),
        );

        assert!(
            exact
                .normalize(&photo, PhotoFormat::Jpeg, FaceSelection::ExactlyOne)
                .is_ok()
        );
    }

    #[test]
    fn degenerate_landmarks_and_detector_errors_map_to_quality_refusal_and_failure() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let photo = encode(200, 200, ImageFormat::Jpeg);
        let degenerate = Detection {
            landmarks: [50.0; 10],
            ..face(20.0, 20.0, 80.0, 0.9)
        };
        let bad_landmarks = PhotoNormalizer::new(
            ScriptedDetector::returning(vec![degenerate]),
            default_limits(),
        );

        assert!(matches!(
            bad_landmarks.normalize(&photo, PhotoFormat::Jpeg, FaceSelection::ExactlyOne),
            Err(NormalizeError::Refused {
                reason: PhotoRefusal::Quality,
                faces_found: 1,
            })
        ));

        let broken_detector = PhotoNormalizer::new(ScriptedDetector::failing(), default_limits());

        assert!(matches!(
            broken_detector.normalize(&photo, PhotoFormat::Jpeg, FaceSelection::ExactlyOne),
            Err(NormalizeError::Failed(_))
        ));
    }
}
