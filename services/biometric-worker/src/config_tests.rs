use crate::ConfigError;
use crate::ServiceConfig;
use facepay_platform::MachineBudget;
use facepay_platform::testing::TestLogging;
use serde_json::Value;
use serde_json::json;
use std::num::NonZeroUsize;

fn base() -> Value {
    json!({
        "nats_url": "nats://127.0.0.1:4222",
        "model_path": "model.onnx",
        "model_sha256": "00",
        "model_id": "sface",
        "model_version": "1",
        "dimension": 128,
        "min_face_confidence": 0.5,
        "min_sharpness": 20.0,
        "detector_model_path": "detector.onnx",
        "detector_model_sha256": "00",
        "detector_score_threshold": 0.6,
        "detector_nms_threshold": 0.3,
        "max_photo_bytes": 1024,
        "max_photo_pixels": 1_000_000,
        "min_face_side": 40.0,
    })
}

fn config(extra: &Value) -> ServiceConfig {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let mut value = base();

    if let (Some(target), Some(extra)) = (value.as_object_mut(), extra.as_object()) {
        for (key, setting) in extra {
            target.insert(key.clone(), setting.clone());
        }
    }

    serde_json::from_value(value).unwrap()
}

fn budget(cpus: usize) -> MachineBudget {
    MachineBudget::fixed(NonZeroUsize::new(cpus).unwrap(), None)
}

fn refused(
    config: &ServiceConfig,
    cpus: usize,
) -> &'static str {
    let verdict = config
        .validate()
        .and_then(|()| config.resolve_limits(&budget(cpus)).map(|_| ()));

    match verdict {
        Err(ConfigError::Setting(name)) => name,
        other => panic!("expected a refused setting, got {other:?}"),
    }
}

#[test]
fn the_defaults_fill_every_gap_from_the_machine() {
    let config = config(&json!({}));

    config.validate().unwrap();

    let limits = config.resolve_limits(&budget(8)).unwrap();

    assert_eq!(limits.inference_start, 7);
    assert_eq!(limits.inference_max, 8);
    assert_eq!(limits.inference_min, 1);
    assert_eq!(limits.max_waiting_inferences, 14);
    assert_eq!(limits.photo_concurrency, 4);
    assert!(!config.adaptive.enabled);
}

#[test]
fn a_one_cpu_machine_still_gets_one_slot_and_one_photo() {
    let limits = config(&json!({})).resolve_limits(&budget(1)).unwrap();

    assert_eq!(limits.inference_start, 1);
    assert_eq!(limits.inference_max, 1);
    assert_eq!(limits.photo_concurrency, 1);
    assert_eq!(limits.max_waiting_inferences, 2);
}

#[test]
fn explicit_settings_win_over_the_machine() {
    let limits = config(&json!({
        "photo_concurrency": 2,
        "inference_concurrency": 3,
        "inference_max_concurrency": 5,
        "max_waiting_inferences": 0,
    }))
    .resolve_limits(&budget(32))
    .unwrap();

    assert_eq!(limits.photo_concurrency, 2);
    assert_eq!(limits.inference_start, 3);
    assert_eq!(limits.inference_max, 5);
    assert_eq!(limits.max_waiting_inferences, 0);
}

#[test]
fn a_start_above_the_machine_raises_the_default_maximum_with_it() {
    let limits = config(&json!({"inference_concurrency": 1000}))
        .resolve_limits(&budget(4))
        .unwrap();

    assert_eq!(limits.inference_start, 1000);
    assert_eq!(limits.inference_max, 1000);
}

#[test]
fn a_zero_inference_concurrency_is_refused() {
    assert_eq!(
        refused(&config(&json!({"inference_concurrency": 0})), 4),
        "inference_concurrency"
    );
}

#[test]
fn a_zero_inference_maximum_is_refused() {
    assert_eq!(
        refused(&config(&json!({"inference_max_concurrency": 0})), 4),
        "inference_max_concurrency"
    );
}

#[test]
fn a_zero_photo_concurrency_is_still_refused() {
    assert_eq!(
        refused(&config(&json!({"photo_concurrency": 0})), 4),
        "photo_concurrency"
    );
}

#[test]
fn a_start_above_the_maximum_is_refused() {
    assert_eq!(
        refused(
            &config(&json!({"inference_concurrency": 6, "inference_max_concurrency": 4})),
            8
        ),
        "inference_concurrency"
    );
}

#[test]
fn a_minimum_above_the_start_is_refused() {
    assert_eq!(
        refused(
            &config(&json!({"inference_concurrency": 2, "adaptive": {"min_concurrency": 3}})),
            8
        ),
        "adaptive.min_concurrency"
    );
}

#[test]
fn a_zero_minimum_is_refused() {
    assert_eq!(
        refused(&config(&json!({"adaptive": {"min_concurrency": 0}})), 4),
        "adaptive.min_concurrency"
    );
}

#[test]
fn a_queue_timeout_outside_its_range_is_refused() {
    for timeout in [0, 60_001] {
        assert_eq!(
            refused(&config(&json!({"inference_queue_timeout_ms": timeout})), 4),
            "inference_queue_timeout_ms",
            "timeout {timeout}"
        );
    }
}

#[test]
fn a_target_outside_fifty_to_four_thousand_is_refused() {
    for target in [49, 4_001] {
        assert_eq!(
            refused(&config(&json!({"adaptive": {"target_p90_ms": target}})), 4),
            "adaptive.target_p90_ms",
            "target {target}"
        );
    }
}

#[test]
fn an_interval_outside_its_range_is_refused() {
    for interval in [99, 60_001] {
        assert_eq!(
            refused(&config(&json!({"adaptive": {"interval_ms": interval}})), 4),
            "adaptive.interval_ms",
            "interval {interval}"
        );
    }
}

#[test]
fn a_wait_that_could_outlast_the_gateway_timeout_is_refused() {
    // Two waits of 2.4 s and two runs at 400 ms are 5.6 s: the gateway gives up at 5 s.
    assert_eq!(
        refused(&config(&json!({"inference_queue_timeout_ms": 2_400})), 4),
        "inference_queue_timeout_ms"
    );
}

#[test]
fn the_waits_and_runs_may_come_close_to_the_gateway_timeout_but_not_reach_it() {
    // 2 * 2000 + 2 * 400 = 4800 ms < 5000 ms.
    config(&json!({"inference_queue_timeout_ms": 2_000}))
        .resolve_limits(&budget(4))
        .unwrap();

    // 2 * 2100 + 2 * 400 = 5000 ms, not below 5000 ms.
    assert_eq!(
        refused(&config(&json!({"inference_queue_timeout_ms": 2_100})), 4),
        "inference_queue_timeout_ms"
    );
}

#[test]
fn the_adaptive_settings_are_read_from_their_own_section() {
    let config = config(&json!({"adaptive": {"enabled": true, "target_p90_ms": 250}}));

    assert!(config.adaptive.enabled);
    assert_eq!(config.adaptive.target_p90_ms, 250);
    assert_eq!(config.adaptive.interval_ms, 2_000);
    assert_eq!(config.adaptive.min_concurrency, 1);
}
