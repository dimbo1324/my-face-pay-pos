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

async fn spawn_metrics_service(body: &'static str) -> String {
    let app = Router::new()
        .route("/health/live", get(|| async { r#"{"status":"ok"}"# }))
        .route("/health/ready", get(|| async { r#"{"status":"ok"}"# }))
        .route("/metrics", get(move || async move { body }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind test metrics service");
    let address = listener.local_addr().expect("test metrics address");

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

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn live_ready_and_metrics_run_in_parallel_with_per_probe_latency() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let base_url = spawn_slow_health_service().await;
    let targets = vec![("slow".to_owned(), base_url)];

    let response = probe_services_cached(&HealthMetricsCache::default(), &targets, 60_000).await;
    let payload = serde_json::to_value(&response).expect("serialise health payload");
    let service = &payload["services"][0];
    let live = service["probeLatencyMs"]["live"]
        .as_u64()
        .expect("live latency");
    let ready = service["probeLatencyMs"]["ready"]
        .as_u64()
        .expect("ready latency");
    let total = service["latencyMs"].as_u64().expect("total latency");

    assert!(live >= SLOW_HEALTH_DELAY_MS, "live {live}");
    assert!(ready >= SLOW_HEALTH_DELAY_MS, "ready {ready}");
    assert!(service["probeLatencyMs"]["metrics"].is_u64());
    assert!(
        total < live + ready,
        "probes ran one after another: {total} >= {live} + {ready}"
    );
    assert_eq!(service["live"]["ok"], true);
    assert_eq!(service["ready"]["ok"], true);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn match_rate_counts_only_the_exact_matched_label() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let base_url = spawn_metrics_service(concat!(
        "# TYPE facepay_identifications_total counter\n",
        "facepay_identifications_total{outcome=\"matched\",service=\"identity\"} 3\n",
        "facepay_identifications_total{outcome=\"not_matched\",service=\"identity\"} 1\n",
        "facepay_payments_total{outcome=\"approved\"} 2\n",
        "facepay_payments_total{outcome=\"not_approved\"} 5\n",
    ))
    .await;
    let targets = vec![("identity".to_owned(), base_url)];

    let response = probe_services_cached(&HealthMetricsCache::default(), &targets, 60_000).await;
    let payload = serde_json::to_value(&response).expect("serialise health payload");

    assert_eq!(payload["summary"]["identificationsTotal"], 4);
    assert_eq!(payload["summary"]["matchRatePct"], 75.0);
    assert_eq!(payload["summary"]["paymentsTotal"], 7);
    assert_eq!(payload["summary"]["paymentsApproved"], 2);
}
