//! Stand-ins for the face model, for tests only (feature `testing`).
//!
//! [`DeterministicEmbedder`] describes a crop by the average brightness of a 8×8 grid, so
//! identical images give identical vectors, slightly noisy copies give nearby vectors, and
//! different patterns give distant ones. It recognises nothing about real faces.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::chunks_exact_to_as_chunks
)]

use crate::Embedder;
use crate::LivenessChecker;
use crate::LivenessInput;
use crate::ModelError;
use facepay_proto::facepay::common::v1::FaceCrop;
use facepay_proto::facepay::common::v1::LivenessResult;
use facepay_proto::facepay::common::v1::LivenessVerdict;
use facepay_proto::facepay::common::v1::ModelRef;
use facepay_proto::facepay::common::v1::face_crop::PixelFormat;

const SIDE: usize = 112;
const GRID: usize = 8;

/// A 112×112 RGB crop whose pattern depends on `seed`: the same seed is the same "face".
pub fn crop(seed: u32) -> FaceCrop {
    crop_with_noise(seed, 0)
}

/// Like [`crop`] with a few pixels perturbed, as a second photo of the same person.
pub fn crop_with_noise(
    seed: u32,
    noise: u32,
) -> FaceCrop {
    let mut data = Vec::with_capacity(SIDE * SIDE * 3);

    for y in 0..SIDE {
        for x in 0..SIDE {
            let cell = (y * GRID / SIDE) * GRID + (x * GRID / SIDE);
            let hash = (cell as u32 + 1)
                .wrapping_mul(2_654_435_761)
                .wrapping_add(seed.wrapping_mul(40_503));
            let base = (hash >> 8) as u8;
            let jitter = if noise == 0 {
                0
            } else {
                ((x as u32 * 7 + y as u32 * 13) % (noise + 1)) as u8
            };

            data.extend_from_slice(&[base.saturating_add(jitter); 3]);
        }
    }

    FaceCrop {
        format: PixelFormat::Rgb24 as i32,
        width: SIDE as u32,
        height: SIDE as u32,
        data,
    }
}

#[derive(Debug, Default)]
pub struct DeterministicEmbedder;

impl DeterministicEmbedder {
    pub fn new() -> Self {
        Self
    }

    pub const DIMENSION: u32 = (GRID * GRID) as u32;
}

impl Embedder for DeterministicEmbedder {
    fn model(&self) -> ModelRef {
        ModelRef {
            model_id: "test-grid".to_owned(),
            model_version: "1".to_owned(),
            dimension: Self::DIMENSION,
        }
    }

    fn embed(
        &self,
        crop: &FaceCrop,
    ) -> Result<Vec<f32>, ModelError> {
        let mut sums = [0_f32; GRID * GRID];
        let mut counts = [0_f32; GRID * GRID];

        for (index, pixel) in crop.data.chunks_exact(3).enumerate() {
            let (y, x) = (index / SIDE, index % SIDE);
            let cell = (y * GRID / SIDE) * GRID + (x * GRID / SIDE);

            sums[cell] += f32::from(pixel[0]);
            counts[cell] += 1.0;
        }

        let means: Vec<f32> = sums
            .iter()
            .zip(counts)
            .map(|(sum, count)| sum / count.max(1.0))
            .collect();
        let average = means.iter().sum::<f32>() / means.len() as f32;

        Ok(means.into_iter().map(|mean| mean - average).collect())
    }
}

/// Always answers with the same verdict.
#[derive(Debug)]
pub struct ScriptedLiveness {
    verdict: LivenessVerdict,
}

impl ScriptedLiveness {
    pub fn new(verdict: LivenessVerdict) -> Self {
        Self { verdict }
    }
}

impl LivenessChecker for ScriptedLiveness {
    fn check(
        &self,
        _input: &LivenessInput<'_>,
    ) -> Result<LivenessResult, ModelError> {
        Ok(LivenessResult {
            verdict: self.verdict as i32,
            score: if self.verdict == LivenessVerdict::Live {
                0.99
            } else {
                0.1
            },
            model_id: "scripted".to_owned(),
            model_version: "1".to_owned(),
        })
    }
}
