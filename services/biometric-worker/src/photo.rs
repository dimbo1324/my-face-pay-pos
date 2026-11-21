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
