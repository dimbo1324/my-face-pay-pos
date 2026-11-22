use facepay_proto::facepay::biometrics::v1::ExtractRequest;
use facepay_proto::facepay::common::v1::EncodedImage;
use facepay_proto::facepay::common::v1::Envelope;
use facepay_proto::facepay::common::v1::FaceCrop;
use facepay_proto::facepay::common::v1::QualityReport;
use facepay_proto::facepay::common::v1::encoded_image::Encoding;
use facepay_proto::facepay::common::v1::face_crop::PixelFormat;
use image::ImageFormat;
use image::Rgb;
use image::RgbImage;
use std::io::Cursor;

/// The service name the generator's envelopes carry.
const SOURCE: &str = "facepay-loadtest";

/// Side of the aligned crop the worker expects.
const CROP_SIDE: u32 = 112;

/// The wide view is a small JPEG, like the terminal's.
const CONTEXT_WIDTH: u32 = 320;
const CONTEXT_HEIGHT: u32 = 240;

#[derive(Debug, thiserror::Error)]
#[error("the synthetic wide view cannot be encoded: {0}")]
pub struct SyntheticError(String);

/// Frames made up from arithmetic: a gradient with a fixed pseudo-random texture. They are
/// not a face and carry no biometric data, which is the point: a load test never needs a
/// real person's picture. The models still run on them, so the cost is real; a worker will
/// usually answer "not live" or "no face", which is a served request all the same.
#[derive(Debug, Clone, Copy)]
pub struct SyntheticFrames;

impl SyntheticFrames {
    /// A 112×112 RGB crop.
    pub fn crop() -> FaceCrop {
        let image = Self::texture(CROP_SIDE, CROP_SIDE);

        FaceCrop {
            format: PixelFormat::Rgb24 as i32,
            width: CROP_SIDE,
            height: CROP_SIDE,
            data: image.into_raw(),
        }
    }

    /// A JPEG wide view, so the worker's decoder and face detector have work to do.
    ///
    /// # Errors
    ///
    /// Fails when the image cannot be encoded.
    pub fn context() -> Result<EncodedImage, SyntheticError> {
        let image = Self::texture(CONTEXT_WIDTH, CONTEXT_HEIGHT);
        let mut bytes = Cursor::new(Vec::new());

        image
            .write_to(&mut bytes, ImageFormat::Jpeg)
            .map_err(|error| SyntheticError(error.to_string()))?;

        Ok(EncodedImage {
            encoding: Encoding::Jpeg as i32,
            width: CONTEXT_WIDTH,
            height: CONTEXT_HEIGHT,
            data: bytes.into_inner(),
        })
    }

    /// The decoded wide view, for the paths that call the liveness model directly.
    pub fn wide_view() -> RgbImage {
        Self::texture(CONTEXT_WIDTH, CONTEXT_HEIGHT)
    }

    /// An extraction request with a quality report high enough to pass any sane limit, so the
    /// models are reached rather than the quality check.
    ///
    /// # Errors
    ///
    /// Fails when the wide view cannot be encoded.
    pub fn request(request_id: &str) -> Result<ExtractRequest, SyntheticError> {
        Ok(ExtractRequest {
            envelope: Some(Envelope::new(request_id, SOURCE)),
            crop: Some(Self::crop()),
            terminal_quality: Some(QualityReport {
                face_confidence: 0.99,
                sharpness: 5_000.0,
                ..QualityReport::default()
            }),
            context: Some(Self::context()?),
            ..ExtractRequest::default()
        })
    }

    #[allow(clippy::cast_possible_truncation)]
    fn texture(
        width: u32,
        height: u32,
    ) -> RgbImage {
        let mut state: u32 = 0x9E37_79B9;

        RgbImage::from_fn(width, height, |x, y| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;

            let noise = (state & 0x1F) as u8;
            let red = ((x * 255) / width.max(1)) as u8;
            let green = ((y * 255) / height.max(1)) as u8;

            Rgb([
                red.saturating_add(noise),
                green.saturating_add(noise),
                128_u8.saturating_add(noise),
            ])
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_crop_is_a_112_square_of_rgb() {
        let crop = SyntheticFrames::crop();

        assert_eq!((crop.width, crop.height), (112, 112));
        assert_eq!(crop.data.len(), 112 * 112 * 3);
        assert_eq!(crop.format, PixelFormat::Rgb24 as i32);
    }

    #[test]
    fn the_wide_view_is_a_jpeg_of_its_declared_size() {
        let context = SyntheticFrames::context().unwrap();
        let decoded = image::load_from_memory_with_format(&context.data, ImageFormat::Jpeg)
            .unwrap()
            .to_rgb8();

        assert_eq!(context.encoding, Encoding::Jpeg as i32);
        assert_eq!(decoded.dimensions(), (context.width, context.height));
        assert!(context.width <= 512 && context.height <= 512);
    }

    #[test]
    fn the_frames_are_the_same_every_time() {
        assert_eq!(SyntheticFrames::crop(), SyntheticFrames::crop());
    }

    #[test]
    fn the_request_clears_every_quality_limit_the_stands_use() {
        let request = SyntheticFrames::request("r1").unwrap();
        let quality = request.terminal_quality.unwrap();

        assert!(quality.face_confidence > 0.9);
        assert!(quality.sharpness > 1_000.0);
        assert!(request.context.is_some());
    }
}
