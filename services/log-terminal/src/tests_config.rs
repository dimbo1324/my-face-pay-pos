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

const COMPOSE: &str = include_str!("../../../docker-compose.yml");

#[test]
#[expect(
    clippy::result_large_err,
    reason = "figment::Jail fixes the closure error type"
)]
fn the_compose_value_of_the_health_targets_survives_the_real_loader() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let value = COMPOSE
        .lines()
        .find_map(|line| {
            line.trim()
                .strip_prefix("FACEPAY_LOG_TERMINAL__HEALTH_TARGETS:")
        })
        .expect("docker-compose.yml sets the health targets")
        .trim()
        .to_owned();

    figment::Jail::expect_with(|jail| {
        jail.set_env("FACEPAY_LOG_TERMINAL__HEALTH_TARGETS", &value);

        let config: ServiceConfig = facepay_platform::load_service_config("log-terminal")
            .map_err(|error| error.to_string())?;
        let names_and_urls: Vec<(&str, &str)> = config
            .health_targets
            .iter()
            .map(|target| (target.name.as_str(), target.url.as_str()))
            .collect();

        assert_eq!(
            names_and_urls,
            vec![
                ("gateway", "http://gateway:8080"),
                ("identity-service", "http://identity-service:8080"),
                ("biometric-worker", "http://biometric-worker:8080"),
                ("audit-service", "http://audit-service:8080"),
                ("payment-adapter", "http://payment-adapter:8080"),
                ("log-terminal", "http://127.0.0.1:8080"),
            ]
        );

        Ok(())
    });
}
