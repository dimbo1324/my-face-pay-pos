use crate::HealthTargetConfig;
use crate::ServiceConfig;
use facepay_platform::testing::TestLogging;
use serde_json::json;

fn parsed(value: serde_json::Value) -> Result<ServiceConfig, serde_json::Error> {
    serde_json::from_value(value)
}

#[test]
fn health_targets_come_from_a_list() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let config = parsed(json!({
        "health_targets": [{ "name": "gateway", "url": "http://gateway:8080/" }]
    }))
    .expect("list form");

    assert_eq!(
        config.resolved_health_targets(),
        vec![("gateway".to_owned(), "http://gateway:8080".to_owned())]
    );
}

#[test]
fn health_targets_come_from_the_text_of_an_environment_variable() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let config = parsed(json!({
        "health_targets": "gateway=http://gateway:8080, identity-service=http://identity-service:8080,log-terminal=http://127.0.0.1:8080"
    }))
    .expect("text form");

    assert_eq!(
        config.health_targets,
        vec![
            HealthTargetConfig {
                name: "gateway".to_owned(),
                url: "http://gateway:8080".to_owned(),
            },
            HealthTargetConfig {
                name: "identity-service".to_owned(),
                url: "http://identity-service:8080".to_owned(),
            },
            HealthTargetConfig {
                name: "log-terminal".to_owned(),
                url: "http://127.0.0.1:8080".to_owned(),
            },
        ]
    );
}

#[test]
fn a_malformed_text_target_refuses_the_configuration() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    for text in ["gateway", "=http://x:8080", "gateway="] {
        assert!(
            parsed(json!({ "health_targets": text })).is_err(),
            "`{text}` must be refused"
        );
    }
}

#[test]
fn without_targets_a_developer_machine_keeps_the_loopback_defaults() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let config = ServiceConfig::default();

    assert_eq!(
        config.resolved_health_targets().first(),
        Some(&("gateway".to_owned(), "http://127.0.0.1:8080".to_owned()))
    );
}
