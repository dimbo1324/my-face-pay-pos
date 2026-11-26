use crate::health_metrics::HealthMetricsCache;
use crate::health_metrics::ServiceHealthState;
use crate::health_metrics::probe_services_cached;
use axum::Router;
use axum::routing::get;
use facepay_platform::testing::TestLogging;
use std::time::Duration;

const SLOW_HEALTH_DELAY_MS: u64 = 60;

async fn spawn_slow_health_service() -> String {
    let app = Router::new()
        .route("/health/live", get(slow_ok))
        .route("/health/ready", get(slow_ok));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind test health service");
    let address = listener.local_addr().expect("test health address");

    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    format!("http://{address}")
}

async fn slow_ok() -> &'static str {
    tokio::time::sleep(Duration::from_millis(SLOW_HEALTH_DELAY_MS)).await;
    r#"{"status":"ok","service":"slow","version":"1.0.0"}"#
}

#[test]
fn health_state_is_down_when_not_live_or_ready_and_degraded_only_above_threshold() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    assert_eq!(
        ServiceHealthState::classify(true, true, 1500, 1500),
        ServiceHealthState::Ok
    );
    assert_eq!(
        ServiceHealthState::classify(true, true, 1501, 1500),
        ServiceHealthState::Degraded
    );
    assert_eq!(
        ServiceHealthState::classify(true, false, 10, 1500),
        ServiceHealthState::Down
    );
    assert_eq!(
        ServiceHealthState::classify(false, true, 10, 1500),
        ServiceHealthState::Down
    );
    assert_eq!(
        ServiceHealthState::classify(false, false, 9000, 1500),
        ServiceHealthState::Down
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn slow_ready_service_is_reported_degraded_but_still_counted_up() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let base_url = spawn_slow_health_service().await;
    let targets = vec![("slow".to_owned(), base_url)];

    let degraded = probe_services_cached(&HealthMetricsCache::default(), &targets, 10).await;
    let payload = serde_json::to_value(&degraded).expect("serialise health payload");

    assert_eq!(payload["degradedThresholdMs"], 10);
    assert_eq!(payload["summary"]["servicesUp"], 1);
    assert_eq!(payload["summary"]["servicesDegraded"], 1);
    assert_eq!(payload["services"][0]["healthy"], true);
    assert_eq!(payload["services"][0]["status"], "degraded");

    let fine = probe_services_cached(&HealthMetricsCache::default(), &targets, 60_000).await;
    let payload = serde_json::to_value(&fine).expect("serialise health payload");

    assert_eq!(payload["summary"]["servicesDegraded"], 0);
    assert_eq!(payload["services"][0]["status"], "ok");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn unreachable_service_is_down_never_degraded() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("reserve a port");
    let address = listener.local_addr().expect("reserved address");
    drop(listener);
    let targets = vec![("gone".to_owned(), format!("http://{address}"))];

    let response = probe_services_cached(&HealthMetricsCache::default(), &targets, 0).await;
    let payload = serde_json::to_value(&response).expect("serialise health payload");

    assert_eq!(payload["summary"]["servicesUp"], 0);
    assert_eq!(payload["summary"]["servicesDegraded"], 0);
    assert_eq!(payload["services"][0]["healthy"], false);
    assert_eq!(payload["services"][0]["status"], "down");
}
