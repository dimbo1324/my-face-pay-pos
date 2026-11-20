use facepay_proto::facepay::common::v1::EncodedImage;
use facepay_proto::facepay::common::v1::encoded_image::Encoding;
use image::ImageFormat;
use image::ImageReader;
use image::Limits;
use image::RgbImage;
use std::io::Cursor;

/// Longest side of a context image; the gateway enforces the same limit
/// (`CONTEXT_MAX_SIDE`), the worker checks it again because the bytes came from a terminal.
pub(crate) const MAX_SIDE: u32 = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(crate) enum ContextError {
    #[error("the context image is neither RGB24 nor JPEG")]
    Encoding,
    #[error("the context image size is outside 1..=512")]
    Size,
    #[error("the context image bytes do not match its declared size")]
    Length,
    #[error("the context image cannot be decoded")]
    Undecodable,
}

/// The wide view around the face that a terminal sends with its crop, decoded for the
/// liveness check. It lives only in memory, for one request.
#[derive(Debug)]
pub(crate) struct ContextImage;

impl ContextImage {
    /// Decodes `image` under the size limits. A JPEG must decode to exactly the declared size;
    /// its EXIF orientation, if any, is applied, so the face stands upright.
    pub(crate) fn decode(image: &EncodedImage) -> Result<RgbImage, ContextError> {
        let (width, height) = (image.width, image.height);

        if !(1..=MAX_SIDE).contains(&width) || !(1..=MAX_SIDE).contains(&height) {
            return Err(ContextError::Size);
        }

        match Encoding::try_from(image.encoding) {
            Ok(Encoding::Rgb24) => {
                let expected = u64::from(width) * u64::from(height) * 3;

                if u64::try_from(image.data.len()).ok() != Some(expected) {
                    return Err(ContextError::Length);
                }

                RgbImage::from_raw(width, height, image.data.clone()).ok_or(ContextError::Length)
            }
            Ok(Encoding::Jpeg) => Self::jpeg(&image.data, width, height),
            Ok(Encoding::Unspecified) | Err(_) => Err(ContextError::Encoding),
        }
    }

    fn jpeg(
        data: &[u8],
        width: u32,
        height: u32,
    ) -> Result<RgbImage, ContextError> {
        let mut limits = Limits::default();

        limits.max_image_width = Some(MAX_SIDE);
        limits.max_image_height = Some(MAX_SIDE);
        limits.max_alloc = Some(
            u64::from(MAX_SIDE) * u64::from(MAX_SIDE) * 4
                + u64::try_from(data.len()).unwrap_or(u64::MAX),
        );

        let mut reader = ImageReader::with_format(Cursor::new(data), ImageFormat::Jpeg);

        reader.limits(limits);

        let mut decoder = reader
            .into_decoder()
            .map_err(|_| ContextError::Undecodable)?;

        if image::ImageDecoder::dimensions(&decoder) != (width, height) {
            return Err(ContextError::Length);
        }

        let orientation = image::ImageDecoder::orientation(&mut decoder)
            .unwrap_or(image::metadata::Orientation::NoTransforms);
        let mut picture =
            image::DynamicImage::from_decoder(decoder).map_err(|_| ContextError::Undecodable)?;

        picture.apply_orientation(orientation);

        Ok(picture.into_rgb8())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgb(
        width: u32,
        height: u32,
    ) -> EncodedImage {
        EncodedImage {
            encoding: Encoding::Rgb24 as i32,
            width,
            height,
            data: vec![7; (width * height * 3) as usize],
        }
    }

    fn jpeg(
        width: u32,
        height: u32,
    ) -> EncodedImage {
        let picture = RgbImage::from_pixel(width, height, image::Rgb([90, 120, 150]));
        let mut bytes = Vec::new();

        picture
            .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Jpeg)
            .unwrap();

        EncodedImage {
            encoding: Encoding::Jpeg as i32,
            width,
            height,
            data: bytes,
        }
    }

    #[test]
    fn rgb24_and_jpeg_decode_to_their_declared_size() {
        let raw = ContextImage::decode(&rgb(4, 3)).unwrap();
        let compressed = ContextImage::decode(&jpeg(32, 24)).unwrap();

        assert_eq!(raw.dimensions(), (4, 3));
        assert_eq!(raw.get_pixel(3, 2).0, [7, 7, 7]);
        assert_eq!(compressed.dimensions(), (32, 24));
    }

    #[test]
    fn a_size_outside_the_limits_is_refused() {
        for (width, height) in [(0, 10), (10, 0), (513, 10), (10, 513)] {
            let image = EncodedImage {
                width,
                height,
                ..rgb(1, 1)
            };

            assert_eq!(ContextImage::decode(&image), Err(ContextError::Size));
        }
    }

    #[test]
    fn bytes_that_do_not_match_the_size_are_refused() {
        let mut short = rgb(4, 3);

        short.data.pop();

        let mut long = rgb(4, 3);

        long.data.push(0);

        let mut misdeclared = jpeg(32, 24);

        misdeclared.width = 31;

        assert_eq!(ContextImage::decode(&short), Err(ContextError::Length));
        assert_eq!(ContextImage::decode(&long), Err(ContextError::Length));
        assert_eq!(
            ContextImage::decode(&misdeclared),
            Err(ContextError::Length)
        );
    }

    #[test]
    fn an_unknown_encoding_or_broken_jpeg_is_refused() {
        let mut unknown = rgb(2, 2);

        unknown.encoding = 0;

        let broken = EncodedImage {
            data: vec![0xFF, 0xD8, 0x00, 0x01],
            ..jpeg(8, 8)
        };

        assert_eq!(ContextImage::decode(&unknown), Err(ContextError::Encoding));
        assert_eq!(
            ContextImage::decode(&broken),
            Err(ContextError::Undecodable)
        );
    }
}
