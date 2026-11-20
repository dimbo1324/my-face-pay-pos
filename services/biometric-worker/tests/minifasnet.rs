//! The real `MiniFASNet` networks. They are git-ignored; `models-storage/convert_to_onnx.py`
//! puts them in `models-storage/cache/`. Without the files these tests log a warning and
//! return, unless `FACEPAY_REQUIRE_MODELS=1`, which makes a missing file a failure (CI).
//!
//! `FACEPAY_LIVENESS_SAMPLES` may name a folder of JPEG photos whose names start with `real`
//! or `fake` (for example the authors' `images/sample`, renamed); each is then checked end to
//! end with `YuNet` and both networks. The photos are never committed.
#![allow(clippy::expect_used)]

use biometric_worker::DetectorThresholds;
use biometric_worker::LivenessChecker;
use biometric_worker::LivenessInput;
use biometric_worker::LoadError;
use biometric_worker::MiniFasLiveness;
use biometric_worker::OnnxPatchClassifier;
use biometric_worker::PATCH_SIDE;
use biometric_worker::PatchClassifier;
use biometric_worker::YuNetDetector;
use biometric_worker::testing::crop;
use facepay_platform::testing::TestLogging;
use facepay_proto::facepay::common::v1::LivenessVerdict;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

const V2: &str = "liveness_minifasnet_v2_2.7_80x80.onnx";
const V2_SHA256: &str = "1cb86b65b7e204950a10a868049e1012c0892f6f908dc93587f29cf3b3794419";
const V1SE: &str = "liveness_minifasnet_v1se_4.0_80x80.onnx";
const V1SE_SHA256: &str = "0a4539e34fd8428967614df33657edbc8ffc0404049104a22dc7eb1589f378a9";
const YUNET: &str = "face_detection_yunet_2023mar.onnx";
const YUNET_SHA256: &str = "8f2383e4dd3cfbb4553ea8718107fc0423210dc964f9f4280604804ed2552fa4";

fn cached(name: &str) -> Option<PathBuf> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../models-storage/cache")
        .join(name);

    if path.exists() {
        return Some(path);
    }

    assert!(
        std::env::var("FACEPAY_REQUIRE_MODELS").as_deref() != Ok("1"),
        "{name} is required but missing: run models-storage/convert_to_onnx.py"
    );
    tracing::warn!(model = name, "model file is absent; the test is skipped");

    None
}

/// The input `convert_to_onnx.py` fed to `PyTorch`: value = (channel * 97 + y * 13 + x * 7) mod
/// 256.
#[allow(clippy::cast_precision_loss)]
fn probe() -> Vec<f32> {
    let mut planar = Vec::with_capacity(3 * PATCH_SIDE * PATCH_SIDE);

    for channel in 0..3 {
        for y in 0..PATCH_SIDE {
            for x in 0..PATCH_SIDE {
                planar.push(((channel * 97 + y * 13 + x * 7) % 256) as f32);
            }
        }
    }

    planar
}

fn reference() -> HashMap<String, Vec<f32>> {
    let text = include_str!("fixtures/minifasnet_reference.json");

    serde_json::from_str(text).expect("the reference logits are valid JSON")
}

#[test]
fn both_networks_give_the_logits_pytorch_gave() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let reference = reference();

    for (name, sha256) in [(V2, V2_SHA256), (V1SE, V1SE_SHA256)] {
        let Some(path) = cached(name) else {
            return;
        };
        let network = OnnxPatchClassifier::load(&path, sha256).expect("the network loads");
        let logits = network.logits(&probe()).expect("the network runs");
        let expected = &reference[name];

        for (actual, expected) in logits.iter().zip(expected) {
            assert!(
                (actual - expected).abs() < 1e-3,
                "{name}: {logits:?} differs from the reference {expected:?}"
            );
        }
    }
}

#[test]
fn a_network_with_another_checksum_is_refused() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let Some(path) = cached(V2) else {
        return;
    };

    assert!(matches!(
        OnnxPatchClassifier::load(&path, V1SE_SHA256),
        Err(LoadError::ChecksumMismatch { .. })
    ));
}

#[test]
fn sample_photos_get_the_verdict_their_name_says() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let Ok(folder) = std::env::var("FACEPAY_LIVENESS_SAMPLES") else {
        return;
    };
    let (Some(v2), Some(v1se), Some(yunet)) = (cached(V2), cached(V1SE), cached(YUNET)) else {
        return;
    };
    let detector = YuNetDetector::load(
        &yunet,
        YUNET_SHA256,
        DetectorThresholds {
            score: 0.6,
            nms: 0.3,
        },
    )
    .expect("the detector loads");
    let liveness = MiniFasLiveness::load(
        Arc::new(detector),
        (&v2, V2_SHA256),
        (&v1se, V1SE_SHA256),
        0.5,
    )
    .expect("the networks load");

    for entry in std::fs::read_dir(folder).expect("the samples folder is readable") {
        let path = entry.expect("a folder entry").path();
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let expected = if name.starts_with("real") {
            LivenessVerdict::Live
        } else if name.starts_with("fake") {
            LivenessVerdict::Spoof
        } else {
            continue;
        };
        let mut decoder = image::ImageReader::open(&path)
            .and_then(image::ImageReader::with_guessed_format)
            .expect("a readable photo")
            .into_decoder()
            .expect("a decodable photo");
        let orientation = image::ImageDecoder::orientation(&mut decoder)
            .unwrap_or(image::metadata::Orientation::NoTransforms);
        let mut picture = image::DynamicImage::from_decoder(decoder).expect("a decodable photo");

        picture.apply_orientation(orientation);

        let view = picture.into_rgb8();
        let result = liveness
            .check(&LivenessInput {
                aligned: &crop(1),
                context: Some(&view),
            })
            .expect("the check runs");

        assert_eq!(
            result.verdict, expected as i32,
            "{name}: score {}",
            result.score
        );
    }
}
