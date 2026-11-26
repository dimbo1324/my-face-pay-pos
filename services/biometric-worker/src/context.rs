use facepay_proto::facepay::common::v1::EncodedImage;
use facepay_proto::facepay::common::v1::encoded_image::Encoding;
use image::ImageDecoder;
use image::ImageFormat;
use image::ImageReader;
use image::Limits;
use image::RgbImage;
use std::io::Cursor;

/// Longest side of a context image; the gateway enforces the same limit
/// (`CONTEXT_MAX_SIDE`), the worker checks it again because the bytes came from a terminal.
pub(crate) const MAX_SIDE: u32 = 512;
const RGB_CHANNELS: u64 = 3;
const DECODER_MAX_BYTES_PER_PIXEL: u64 = 4;

/// Failure stage while decoding a compressed image under memory and dimension bounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BoundedDecodeError {
    Header,
    Dimensions,
    Data,
}

/// Decodes a compressed image under explicit width, height and allocation caps and applies EXIF
/// orientation when present.
#[derive(Debug, Clone, Copy)]
pub(crate) struct BoundedImageDecoder {
    max_side: u32,
    max_alloc: u64,
}

impl BoundedImageDecoder {
    pub(crate) const fn new(
        max_side: u32,
        max_alloc: u64,
    ) -> Self {
        Self {
            max_side,
            max_alloc,
        }
    }

    pub(crate) fn decode_rgb<F>(
        self,
        data: &[u8],
        format: ImageFormat,
        accept_dimensions: F,
    ) -> Result<RgbImage, BoundedDecodeError>
    where
        F: FnOnce(u32, u32) -> bool,
    {
        let mut limits = Limits::default();

        limits.max_image_width = Some(self.max_side);
        limits.max_image_height = Some(self.max_side);
        limits.max_alloc = Some(self.max_alloc);

        let mut reader = ImageReader::with_format(Cursor::new(data), format);

        reader.limits(limits);

        let mut decoder = reader
            .into_decoder()
            .map_err(|_| BoundedDecodeError::Header)?;
        let (width, height) = decoder.dimensions();

        if !accept_dimensions(width, height) {
            return Err(BoundedDecodeError::Dimensions);
        }

        let orientation = decoder.orientation().unwrap_or_else(|_| {
            tracing::debug!("orientation metadata unreadable; the image is used as is");

            image::metadata::Orientation::NoTransforms
        });
        let mut picture =
            image::DynamicImage::from_decoder(decoder).map_err(|_| BoundedDecodeError::Data)?;

        picture.apply_orientation(orientation);

        Ok(picture.into_rgb8())
    }
}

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
    pub(crate) fn decode(image: EncodedImage) -> Result<RgbImage, ContextError> {
        let (width, height) = (image.width, image.height);

        if !(1..=MAX_SIDE).contains(&width) || !(1..=MAX_SIDE).contains(&height) {
            return Err(ContextError::Size);
        }

        match Encoding::try_from(image.encoding) {
            Ok(Encoding::Rgb24) => {
                let expected = u64::from(width) * u64::from(height) * RGB_CHANNELS;

                if u64::try_from(image.data.len()).ok() != Some(expected) {
                    return Err(ContextError::Length);
                }

                RgbImage::from_raw(width, height, image.data).ok_or(ContextError::Length)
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
        let max_alloc = u64::from(MAX_SIDE)
            .saturating_mul(u64::from(MAX_SIDE))
            .saturating_mul(DECODER_MAX_BYTES_PER_PIXEL)
            .saturating_add(u64::try_from(data.len()).unwrap_or(u64::MAX));

        BoundedImageDecoder::new(MAX_SIDE, max_alloc)
            .decode_rgb(data, ImageFormat::Jpeg, |decoded_width, decoded_height| {
                (decoded_width, decoded_height) == (width, height)
            })
            .map_err(|error| match error {
                BoundedDecodeError::Header | BoundedDecodeError::Data => ContextError::Undecodable,
                BoundedDecodeError::Dimensions => ContextError::Length,
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use facepay_platform::testing::TestLogging;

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
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let raw = ContextImage::decode(rgb(4, 3)).unwrap();
        let compressed = ContextImage::decode(jpeg(32, 24)).unwrap();

        assert_eq!(raw.dimensions(), (4, 3));
        assert_eq!(raw.get_pixel(3, 2).0, [7, 7, 7]);
        assert_eq!(compressed.dimensions(), (32, 24));
    }

    #[test]
    fn exact_min_and_max_side_boundaries_decode_cleanly() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        assert_eq!(
            ContextImage::decode(rgb(1, 1)).unwrap().dimensions(),
            (1, 1)
        );
        assert_eq!(
            ContextImage::decode(rgb(MAX_SIDE, MAX_SIDE))
                .unwrap()
                .dimensions(),
            (MAX_SIDE, MAX_SIDE)
        );
        assert_eq!(
            ContextImage::decode(jpeg(1, 1)).unwrap().dimensions(),
            (1, 1)
        );
        assert_eq!(
            ContextImage::decode(jpeg(MAX_SIDE, MAX_SIDE))
                .unwrap()
                .dimensions(),
            (MAX_SIDE, MAX_SIDE)
        );
    }

    #[test]
    fn a_size_outside_the_limits_is_refused() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        for (width, height) in [(0, 10), (10, 0), (513, 10), (10, 513)] {
            let image = EncodedImage {
                width,
                height,
                ..rgb(1, 1)
            };

            assert_eq!(ContextImage::decode(image), Err(ContextError::Size));
        }
    }

    #[test]
    fn bytes_that_do_not_match_the_size_are_refused() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let mut short = rgb(4, 3);

        short.data.pop();

        let mut long = rgb(4, 3);

        long.data.push(0);

        let mut empty_rgb = rgb(4, 3);

        empty_rgb.data.clear();

        let mut misdeclared_width = jpeg(32, 24);

        misdeclared_width.width = 31;

        let mut misdeclared_height = jpeg(32, 24);

        misdeclared_height.height = 23;

        for bad in [
            short,
            long,
            empty_rgb,
            misdeclared_width,
            misdeclared_height,
        ] {
            assert_eq!(ContextImage::decode(bad), Err(ContextError::Length));
        }
    }

    #[test]
    fn an_unknown_encoding_or_broken_jpeg_is_refused() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        for code in [0, -1, 99] {
            let mut unknown = rgb(2, 2);

            unknown.encoding = code;

            assert_eq!(ContextImage::decode(unknown), Err(ContextError::Encoding));
        }

        let broken = EncodedImage {
            data: vec![0xFF, 0xD8, 0x00, 0x01],
            ..jpeg(8, 8)
        };

        assert_eq!(ContextImage::decode(broken), Err(ContextError::Undecodable));
    }

    #[test]
    fn truncated_empty_and_wrong_format_jpegs_are_undecodable() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let mut truncated = jpeg(32, 24);

        truncated.data.truncate(truncated.data.len() / 2);

        let empty = EncodedImage {
            data: Vec::new(),
            ..jpeg(8, 8)
        };
        let mut png_bytes = Vec::new();

        RgbImage::from_pixel(8, 8, image::Rgb([10, 20, 30]))
            .write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png)
            .unwrap();

        let png_as_jpeg = EncodedImage {
            encoding: Encoding::Jpeg as i32,
            width: 8,
            height: 8,
            data: png_bytes,
        };

        for bad in [truncated, empty, png_as_jpeg] {
            assert_eq!(ContextImage::decode(bad), Err(ContextError::Undecodable));
        }
    }

    #[test]
    fn oversized_jpeg_header_is_stopped_before_decoding_pixels() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let oversized = jpeg(MAX_SIDE + 1, 16);
        let spoofed = EncodedImage {
            encoding: Encoding::Jpeg as i32,
            width: MAX_SIDE,
            height: 16,
            data: oversized.data,
        };

        assert!(matches!(
            ContextImage::decode(spoofed),
            Err(ContextError::Undecodable | ContextError::Length)
        ));
    }
}
