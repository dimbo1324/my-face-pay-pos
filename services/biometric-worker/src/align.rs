use image::Rgb;
use image::RgbImage;
use image::imageops::FilterType;

/// Side of the crop the embedding model expects.
pub(crate) const SIDE: u32 = 112;

/// Where the five landmarks (eye on the image's left, eye on its right, nose, mouth corners)
/// land in the 112×112 `ArcFace` crop. Same template as the terminal's `FaceAligner.kt`.
const TEMPLATE: [f32; 10] = [
    38.2946, 51.6963, 73.5318, 51.5014, 56.0252, 71.7366, 41.5493, 92.3655, 70.7299, 92.2041,
];

/// Below this scale a plain bilinear warp would alias, so the photo is shrunk first.
const SAFE_SCALE: f64 = 0.5;
const LANDMARK_COUNT: f64 = 5.0;
const PIXEL_CENTER_OFFSET: f64 = 0.5;
const MAX_PIXEL_VALUE: f64 = 255.0;

/// Least-squares similarity transform (rotation, uniform scale, translation) in 2D:
/// `destination = [a -b; b a] * source + (tx, ty)`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct SimilarityTransform {
    a: f64,
    b: f64,
    tx: f64,
    ty: f64,
}

impl SimilarityTransform {
    /// `None` when the source points coincide or the fit is not finite.
    fn estimate(
        source: &[f32; 10],
        destination: &[f32; 10],
    ) -> Option<Self> {
        let pairs = || {
            source
                .as_chunks::<2>()
                .0
                .iter()
                .zip(destination.as_chunks::<2>().0)
        };
        let mean = |points: &[f32; 10], axis: usize| {
            points
                .as_chunks::<2>()
                .0
                .iter()
                .map(|point| f64::from(point[axis]))
                .sum::<f64>()
                / LANDMARK_COUNT
        };
        let (source_x, source_y) = (mean(source, 0), mean(source, 1));
        let (destination_x, destination_y) = (mean(destination, 0), mean(destination, 1));
        let (mut dot, mut cross, mut energy) = (0.0_f64, 0.0_f64, 0.0_f64);

        for (from, to) in pairs() {
            let sx = f64::from(from[0]) - source_x;
            let sy = f64::from(from[1]) - source_y;
            let dx = f64::from(to[0]) - destination_x;
            let dy = f64::from(to[1]) - destination_y;

            dot += sx * dx + sy * dy;
            cross += sx * dy - sy * dx;
            energy += sx * sx + sy * sy;
        }

        if !energy.is_finite() || energy <= f64::EPSILON {
            return None;
        }

        let a = dot / energy;
        let b = cross / energy;
        let transform = Self {
            a,
            b,
            tx: destination_x - (a * source_x - b * source_y),
            ty: destination_y - (b * source_x + a * source_y),
        };

        (transform.determinant().is_finite() && transform.determinant() > f64::EPSILON)
            .then_some(transform)
    }

    fn determinant(&self) -> f64 {
        self.a * self.a + self.b * self.b
    }

    fn scale(&self) -> f64 {
        self.determinant().sqrt()
    }

    /// The source position that lands on the destination position `(x, y)`.
    fn invert(
        &self,
        x: f64,
        y: f64,
    ) -> (f64, f64) {
        let (px, py) = (x - self.tx, y - self.ty);
        let determinant = self.determinant();

        (
            (self.a * px + self.b * py) / determinant,
            (self.a * py - self.b * px) / determinant,
        )
    }
}

/// Warps a face to the 112×112 crop the embedder expects, placing the five landmarks on the
/// `ArcFace` template.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FaceAligner;

impl FaceAligner {
    /// `None` when the landmarks are degenerate.
    pub(crate) fn align(
        image: &RgbImage,
        landmarks: &[f32; 10],
    ) -> Option<RgbImage> {
        let transform = SimilarityTransform::estimate(landmarks, &TEMPLATE)?;

        if transform.scale() >= SAFE_SCALE {
            return Some(Self::warp(image, &transform));
        }

        let factor = transform.scale() / SAFE_SCALE;
        let (width, height) = (
            Self::shrunk(image.width(), factor),
            Self::shrunk(image.height(), factor),
        );
        let smaller = image::imageops::resize(image, width, height, FilterType::Triangle);
        let (ratio_x, ratio_y) = (
            f64::from(width) / f64::from(image.width()),
            f64::from(height) / f64::from(image.height()),
        );
        let mut moved = *landmarks;

        for point in moved.as_chunks_mut::<2>().0 {
            #[allow(clippy::cast_possible_truncation)]
            {
                point[0] = (f64::from(point[0]) * ratio_x) as f32;
                point[1] = (f64::from(point[1]) * ratio_y) as f32;
            }
        }

        let transform = SimilarityTransform::estimate(&moved, &TEMPLATE)?;

        Some(Self::warp(&smaller, &transform))
    }

    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    fn shrunk(
        side: u32,
        factor: f64,
    ) -> u32 {
        ((f64::from(side) * factor).round() as u32).clamp(1, side)
    }

    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    fn warp(
        image: &RgbImage,
        transform: &SimilarityTransform,
    ) -> RgbImage {
        let mut crop = RgbImage::new(SIDE, SIDE);

        for (x, y, pixel) in crop.enumerate_pixels_mut() {
            let (source_x, source_y) = transform.invert(
                f64::from(x) + PIXEL_CENTER_OFFSET,
                f64::from(y) + PIXEL_CENTER_OFFSET,
            );

            *pixel = Self::sample(
                image,
                source_x - PIXEL_CENTER_OFFSET,
                source_y - PIXEL_CENTER_OFFSET,
            );
        }

        crop
    }

    /// Bilinear sample at a continuous position (texel centres on integers); texels outside
    /// the image count as black.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    fn sample(
        image: &RgbImage,
        x: f64,
        y: f64,
    ) -> Rgb<u8> {
        let (floor_x, floor_y) = (x.floor(), y.floor());
        let (fraction_x, fraction_y) = (x - floor_x, y - floor_y);
        let mut total = [0.0_f64; 3];

        for (offset_y, weight_y) in [(0.0, 1.0 - fraction_y), (1.0, fraction_y)] {
            for (offset_x, weight_x) in [(0.0, 1.0 - fraction_x), (1.0, fraction_x)] {
                let (texel_x, texel_y) = (floor_x + offset_x, floor_y + offset_y);

                if texel_x < 0.0
                    || texel_y < 0.0
                    || texel_x >= f64::from(image.width())
                    || texel_y >= f64::from(image.height())
                {
                    continue;
                }

                let pixel = image.get_pixel(texel_x as u32, texel_y as u32);
                let weight = weight_x * weight_y;

                for (channel, value) in total.iter_mut().zip(pixel.0) {
                    *channel += weight * f64::from(value);
                }
            }
        }

        Rgb(total.map(|value| value.round().clamp(0.0, MAX_PIXEL_VALUE) as u8))
    }
}
