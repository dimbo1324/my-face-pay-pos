//! The real `SFace` weights. They are git-ignored; `python -I models-storage/fetch_models.py`
//! puts them in `models-storage/cache/`. Without the file these tests log a warning and
//! return, unless `FACEPAY_REQUIRE_MODELS=1`, which makes a missing file a failure (CI).
#![allow(clippy::expect_used)]

use biometric_worker::Embedder;
use biometric_worker::LoadError;
use biometric_worker::SfaceEmbedder;
use biometric_worker::testing::crop;
use facepay_platform::testing::TestLogging;
use facepay_proto::facepay::common::v1::ModelRef;
use std::path::PathBuf;

const SHA256: &str = "0ba9fbfa01b5270c96627c4ef784da859931e02f04419c829e83484087c34e79";

fn model_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../models-storage/cache/face_recognition_sface_2021dec.onnx")
}

fn reference(dimension: u32) -> ModelRef {
    ModelRef {
        model_id: "sface".to_owned(),
        model_version: "2021dec".to_owned(),
        dimension,
    }
}

fn load() -> Option<SfaceEmbedder> {
    let path = model_path();

    if !path.exists() {
        assert!(
            std::env::var("FACEPAY_REQUIRE_MODELS").as_deref() != Ok("1"),
            "the SFace weights are required but missing: run models-storage/fetch_models.py"
        );
        tracing::warn!("SFace weights are absent; the test is skipped");

        return None;
    }

    Some(SfaceEmbedder::load(&path, SHA256, reference(128)).expect("the model loads"))
}

fn cosine(
    left: &[f32],
    right: &[f32],
) -> f32 {
    let dot: f32 = left.iter().zip(right).map(|(a, b)| a * b).sum();
    let norm = |v: &[f32]| v.iter().map(|x| x * x).sum::<f32>().sqrt();

    dot / (norm(left) * norm(right))
}

#[test]
fn a_missing_file_is_refused() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let result = SfaceEmbedder::load(
        &model_path().with_file_name("absent.onnx"),
        SHA256,
        reference(128),
    );

    assert!(matches!(result, Err(LoadError::Unreadable(_))));
}

#[test]
fn a_wrong_checksum_is_refused_before_the_model_is_used() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    if !model_path().exists() {
        return;
    }

    let result = SfaceEmbedder::load(&model_path(), &"0".repeat(64), reference(128));

    assert!(matches!(result, Err(LoadError::ChecksumMismatch { .. })));
}

#[test]
fn a_dimension_that_differs_from_the_configuration_is_refused() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    if !model_path().exists() {
        return;
    }

    let result = SfaceEmbedder::load(&model_path(), SHA256, reference(512));

    assert!(matches!(
        result,
        Err(LoadError::DimensionMismatch {
            expected: 512,
            actual: 128
        })
    ));
}

#[test]
fn it_produces_a_finite_128_value_vector_and_repeats_itself() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let Some(embedder) = load() else { return };
    let first = embedder.embed(&crop(1)).expect("embeds");
    let second = embedder.embed(&crop(1)).expect("embeds again");

    assert_eq!(first.len(), 128);
    assert!(first.iter().all(|value| value.is_finite()));
    assert!(first.iter().any(|value| value.abs() > 1e-6));
    assert_eq!(first, second);
}

#[test]
fn different_images_give_different_vectors() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let Some(embedder) = load() else { return };
    let first = embedder.embed(&crop(1)).expect("embeds");
    let second = embedder.embed(&crop(2)).expect("embeds");

    assert!(cosine(&first, &second) < 0.999);
}

/// Run on demand: `cargo test --release -p biometric-worker --test sface -- --ignored`.
#[test]
#[ignore = "a measurement, not a check"]
fn embedding_latency() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let Some(embedder) = load() else { return };
    let image = crop(3);
    let runs = 50_u32;
    let started = std::time::Instant::now();

    for _ in 0..runs {
        embedder.embed(&image).expect("embeds");
    }

    tracing::info!(
        mean_ms = started.elapsed().as_secs_f64() * 1000.0 / f64::from(runs),
        runs,
        "embedding latency"
    );
}
