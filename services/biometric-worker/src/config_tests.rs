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
    assert!(config.adaptive.enabled, "the regulator is on by default");
    assert!(
        config.adaptive.calibrate,
        "and measures its target at start"
    );
    assert_eq!(config.adaptive.target_p90_ms, None);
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
    // A frame: two waits of 2.4 s and two runs at 400 ms are 5.6 s; the gateway gives up at 5 s.
    assert_eq!(
        refused(
            &config(&json!({
                "inference_queue_timeout_ms": 2_400,
                "adaptive": {"target_p90_ms": 400},
            })),
            4
        ),
        "inference_queue_timeout_ms"
    );
}

#[test]
fn the_frame_path_may_come_close_to_the_gateway_timeout_but_not_reach_it() {
    let frame = |queue: u64| {
        config(&json!({
            "inference_queue_timeout_ms": queue,
            "photo_queue_timeout_ms": 1,
            "adaptive": {"target_p90_ms": 400},
        }))
    };

    // The photo path (1 + 3 * 1000 + 3 * 400 = 4201 ms) fits too, so the frame path decides.
    // 2 * 1000 + 2 * 400 = 2800 ms < 5000 ms.
    frame(1_000).resolve_limits(&budget(4)).unwrap();

    // 2 * 2100 + 2 * 400 = 5000 ms, not below 5000 ms.
    assert_eq!(refused(&frame(2_100), 4), "inference_queue_timeout_ms");
}

#[test]
fn a_photo_wait_that_could_outlast_the_gateway_timeout_is_refused() {
    let photo = |wait: u64| {
        config(&json!({
            "inference_queue_timeout_ms": 900,
            "photo_queue_timeout_ms": wait,
            "adaptive": {"target_p90_ms": 400},
        }))
    };

    // A photo: its wait, three model waits and three runs: 1000 + 2700 + 1200 = 4900 ms.
    photo(1_000).resolve_limits(&budget(4)).unwrap();

    // 1100 + 2700 + 1200 = 5000 ms, not below 5000 ms.
    assert_eq!(refused(&photo(1_100), 4), "photo_queue_timeout_ms");
}

#[test]
fn the_default_waits_fit_and_leave_room_for_a_measured_target() {
    let limits = config(&json!({})).resolve_limits(&budget(4)).unwrap();

    // Defaults: 800 ms for a photo slot and for a model slot. The photo path binds:
    // (4999 - 800 - 3 * 800) / 3 = 599 ms; the frame path would allow (4999 - 1600) / 2 = 1699 ms.
    assert_eq!(limits.max_target, std::time::Duration::from_millis(599));
}

#[test]
fn without_a_target_the_waits_must_still_leave_the_smallest_one() {
    // (4999 - 1 - 3 * 1600) / 3 = 66 ms: room for a measured target of at least 50 ms.
    config(&json!({"inference_queue_timeout_ms": 1_600, "photo_queue_timeout_ms": 1}))
        .resolve_limits(&budget(4))
        .unwrap();

    // (4999 - 1 - 3 * 1630) / 3 = 36 ms: below the smallest target.
    assert_eq!(
        refused(
            &config(&json!({"inference_queue_timeout_ms": 1_630, "photo_queue_timeout_ms": 1})),
            4
        ),
        "photo_queue_timeout_ms"
    );
}

#[test]
fn the_adaptive_settings_are_read_from_their_own_section() {
    let config = config(&json!({"adaptive": {"enabled": true, "target_p90_ms": 250}}));

    assert!(config.adaptive.enabled);
    assert_eq!(config.adaptive.target_p90_ms, Some(250));
    assert_eq!(config.adaptive.interval_ms, 2_000);
    assert_eq!(config.adaptive.min_concurrency, 1);
}

#[test]
fn the_measurement_can_be_switched_off_and_the_regulator_too() {
    let config = config(&json!({"adaptive": {"enabled": false, "calibrate": false}}));

    assert!(!config.adaptive.enabled);
    assert!(!config.adaptive.calibrate);
}

#[test]
fn photo_and_liveness_settings_outside_their_ranges_are_refused() {
    for (setting, extra) in [
        ("min_face_side", json!({"min_face_side": 0.0})),
        ("min_face_side", json!({"min_face_side": -1.0})),
        ("max_photo_bytes", json!({"max_photo_bytes": 0})),
        ("max_photo_pixels", json!({"max_photo_pixels": 0})),
        (
            "photo_queue_timeout_ms",
            json!({"photo_queue_timeout_ms": 0}),
        ),
        (
            "photo_queue_timeout_ms",
            json!({"photo_queue_timeout_ms": 60_001}),
        ),
    ] {
        assert_eq!(refused(&config(&extra), 4), setting, "{extra}");
    }

    let liveness = |threshold: f32| {
        config(&json!({
            "liveness": {
                "v2_model_path": "v2.onnx",
                "v2_model_sha256": "00",
                "v1se_model_path": "v1se.onnx",
                "v1se_model_sha256": "00",
                "threshold": threshold,
            }
        }))
    };

    for bad in [0.0, 1.0, -0.1, 1.5] {
        assert_eq!(refused(&liveness(bad), 4), "liveness.threshold", "{bad}");
    }

    let mut nan_liveness = liveness(0.5);

    nan_liveness.liveness.as_mut().unwrap().threshold = f32::NAN;

    assert_eq!(refused(&nan_liveness, 4), "liveness.threshold");

    let mut nan_face_side = config(&json!({}));

    nan_face_side.min_face_side = f32::NAN;

    assert_eq!(refused(&nan_face_side, 4), "min_face_side");
    assert!(liveness(0.5).validate().is_ok());
}

#[test]
fn check_nats_payload_accepts_up_to_half_and_refuses_larger_photos() {
    let cfg = config(&json!({"max_photo_bytes": 1024}));

    assert!(cfg.check_nats_payload(2048).is_ok());
    assert!(cfg.check_nats_payload(2049).is_ok());

    for payload in [2047, 0] {
        assert!(
            matches!(
                cfg.check_nats_payload(payload),
                Err(ConfigError::PhotoExceedsPayload {
                    photo: 1024,
                    payload: actual,
                }) if actual == payload
            ),
            "payload {payload}"
        );
    }
}
