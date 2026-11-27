//! Parallel service health/metrics probing (`GET /api/v1/health/services`) and optional
//! Prometheus alert proxying (`GET /api/v1/metrics/alerts`).

use facepay_admin::client::HealthProbe as _;
use facepay_admin::client::HealthProbeOutcome;
use facepay_admin::client::HttpAdminClient;
use facepay_admin::error::AdminCliError;
use serde::Deserialize;
use serde::Serialize;
use std::io::Read as _;
use std::sync::Arc;
use std::sync::RwLock;
use std::time::Duration;
use std::time::Instant;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

const PROBE_TIMEOUT_MS: u64 = 1500;

const HEALTH_PROBE_TIMEOUT_SECS: u64 = 2;

const ALERTS_TIMEOUT_SECS: u64 = 2;

const CACHE_TTL_SECS: u64 = 3;

const MAX_METRICS_BYTES: u64 = 2 * 1024 * 1024;

const MAX_ALERTS_BYTES: u64 = 1024 * 1024;

/// Aggregate operational metrics derived from scraped `facepay_*` `OpenMetrics` lines.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthSummary {
    pub services_up: usize,
    /// Services counted in `services_up` whose probe latency exceeded the degraded threshold.
    pub services_degraded: usize,
    pub services_total: usize,
    pub identifications_total: u64,
    pub match_rate_pct: Option<f64>,
    pub payments_total: u64,
    pub payments_approved: u64,
    pub payments_declined: u64,
    pub payments_unknown: u64,
    pub payments_stuck: u64,
    pub liveness_refusals: u64,
    pub audit_outbox_pending: u64,
    pub worker_queue_depth: u64,
    pub gateway_p90_ms: Option<f64>,
}

/// Honest service state: `healthy` alone cannot say that a ready answer took seconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ServiceHealthState {
    /// Live and ready within the latency threshold.
    Ok,
    /// Live and ready, but the probe took longer than the latency threshold.
    Degraded,
    /// Not live or not ready.
    Down,
}

impl ServiceHealthState {
    /// Classifies one service; `latency_ms` (the slower of the live and ready probes) above
    /// `threshold_ms` on a live and ready service means degraded.
    pub const fn classify(
        live_ok: bool,
        ready_ok: bool,
        latency_ms: u64,
        threshold_ms: u64,
    ) -> Self {
        if !(live_ok && ready_ok) {
            Self::Down
        } else if latency_ms > threshold_ms {
            Self::Degraded
        } else {
            Self::Ok
        }
    }
}

/// Latency of each parallel probe of one service, in milliseconds.
#[derive(Debug, Clone, Copy, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeLatency {
    pub live: u64,
    pub ready: u64,
    pub metrics: u64,
}

/// Per-service health and metrics scrape snapshot.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceHealthSnapshot {
    pub name: String,
    pub base_url: String,
    pub healthy: bool,
    pub status: ServiceHealthState,
    pub live: HealthProbeOutcome,
    pub ready: HealthProbeOutcome,
    /// Wall-clock time of the whole probe; live, ready and metrics run in parallel.
    pub latency_ms: u64,
    /// Additive: each probe's own latency.
    pub probe_latency_ms: ProbeLatency,
    pub version: Option<String>,
    pub metrics_reachable: bool,
    pub metrics_count: usize,
}

/// Response payload for `GET /api/v1/health/services`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthServicesResponse {
    pub checked_at: String,
    pub degraded_threshold_ms: u64,
    pub summary: HealthSummary,
    pub services: Vec<ServiceHealthSnapshot>,
}

/// Single alert entry proxied from Prometheus `/api/v1/alerts`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrometheusAlert {
    #[serde(default)]
    pub labels: serde_json::Value,
    #[serde(default)]
    pub annotations: serde_json::Value,
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub active_at: Option<String>,
    #[serde(default)]
    pub value: Option<String>,
}

/// Response payload for `GET /api/v1/metrics/alerts`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AlertsResponse {
    pub prometheus_configured: bool,
    pub prometheus_connected: bool,
    pub grafana_url: String,
    pub alerts: Vec<PrometheusAlert>,
}

#[derive(Debug, Clone)]
struct CachedSnapshot {
    captured_at: Instant,
    response: HealthServicesResponse,
}

/// Short-lived in-memory cache (3s TTL) avoiding burst probes against local services.
#[derive(Debug, Clone, Default)]
pub struct HealthMetricsCache {
    inner: Arc<RwLock<Option<CachedSnapshot>>>,
}

impl HealthMetricsCache {
    pub fn get_fresh(&self) -> Option<HealthServicesResponse> {
        let guard = self.inner.read().ok()?;
        let cached = guard.as_ref()?;

        if cached.captured_at.elapsed() < Duration::from_secs(CACHE_TTL_SECS) {
            Some(cached.response.clone())
        } else {
            None
        }
    }

    pub fn store(
        &self,
        response: HealthServicesResponse,
    ) {
        if let Ok(mut guard) = self.inner.write() {
            *guard = Some(CachedSnapshot {
                captured_at: Instant::now(),
                response,
            });
        }
    }
}

#[derive(Debug, Default)]
struct ParsedMetrics {
    sample_count: usize,
    identifications_total: u64,
    identifications_matched: u64,
    payments_total: u64,
    payments_approved: u64,
    payments_declined: u64,
    payments_unknown: u64,
    payments_stuck: u64,
    liveness_refusals: u64,
    audit_outbox_pending: u64,
    worker_queue_depth: u64,
    gateway_p90_ms: Option<f64>,
}

/// Probes `/health/live`, `/health/ready`, and `/metrics` across `targets` in parallel with a
/// 3-second cache; a ready service slower than `degraded_threshold_ms` is reported `degraded`.
#[tracing::instrument(skip_all, fields(targets = targets.len(), degraded_threshold_ms = degraded_threshold_ms))]
pub async fn probe_services_cached(
    cache: &HealthMetricsCache,
    targets: &[(String, String)],
    degraded_threshold_ms: u64,
) -> HealthServicesResponse {
    if let Some(cached) = cache.get_fresh() {
        return cached;
    }

    let mut handles = Vec::with_capacity(targets.len());

    for (name, base_url) in targets {
        let name = name.clone();
        let base_url = base_url.trim_end_matches('/').to_owned();

        handles.push(tokio::task::spawn_blocking(move || {
            probe_single_service(&name, &base_url, degraded_threshold_ms)
        }));
    }

    let mut services = Vec::with_capacity(targets.len());
    let mut totals = ParsedMetrics::default();

    for handle in handles {
        if let Ok((snapshot, metrics)) = handle.await {
            merge_metrics(&mut totals, &metrics);
            services.push(snapshot);
        }
    }

    let services_total = services.len();
    let services_up = services.iter().filter(|svc| svc.healthy).count();
    let services_degraded = services
        .iter()
        .filter(|svc| svc.status == ServiceHealthState::Degraded)
        .count();

    if services_degraded > 0 {
        tracing::warn!(
            services_degraded,
            degraded_threshold_ms,
            "ready services answered slower than the degraded threshold"
        );
    }
    #[allow(clippy::cast_precision_loss)]
    let match_rate_pct = if totals.identifications_total > 0 {
        Some((totals.identifications_matched as f64 / totals.identifications_total as f64) * 100.0)
    } else {
        None
    };

    let checked_at = OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_else(|_| "unknown".to_owned());

    let response = HealthServicesResponse {
        checked_at,
        degraded_threshold_ms,
        summary: HealthSummary {
            services_up,
            services_degraded,
            services_total,
            identifications_total: totals.identifications_total,
            match_rate_pct,
            payments_total: totals.payments_total,
            payments_approved: totals.payments_approved,
            payments_declined: totals.payments_declined,
            payments_unknown: totals.payments_unknown,
            payments_stuck: totals.payments_stuck,
            liveness_refusals: totals.liveness_refusals,
            audit_outbox_pending: totals.audit_outbox_pending,
            worker_queue_depth: totals.worker_queue_depth,
            gateway_p90_ms: totals.gateway_p90_ms,
        },
        services,
    };

    cache.store(response.clone());
    response
}

/// Proxies `GET {prometheus_url}/api/v1/alerts` with a 2-second timeout when configured.
pub async fn fetch_prometheus_alerts(
    prometheus_url: Option<String>,
    grafana_url: String,
) -> AlertsResponse {
    let Some(base_url) = prometheus_url
        .map(|url| url.trim().trim_end_matches('/').to_owned())
        .filter(|url| !url.is_empty())
    else {
        return AlertsResponse {
            prometheus_configured: false,
            prometheus_connected: false,
            grafana_url,
            alerts: Vec::new(),
        };
    };

    let endpoint = format!("{base_url}/api/v1/alerts");
    let fetched = tokio::task::spawn_blocking(move || fetch_alerts_blocking(&endpoint)).await;

    match fetched {
        Ok(Some(alerts)) => AlertsResponse {
            prometheus_configured: true,
            prometheus_connected: true,
            grafana_url,
            alerts,
        },
        _ => AlertsResponse {
            prometheus_configured: true,
            prometheus_connected: false,
            grafana_url,
            alerts: Vec::new(),
        },
    }
}

fn probe_single_service(
    name: &str,
    base_url: &str,
    degraded_threshold_ms: u64,
) -> (ServiceHealthSnapshot, ParsedMetrics) {
    let started = Instant::now();
    let probe_client = HttpAdminClient::for_health(HEALTH_PROBE_TIMEOUT_SECS, None);
    let live_url = format!("{base_url}/health/live");
    let ready_url = format!("{base_url}/health/ready");
    let metrics_url = format!("{base_url}/metrics");

    let ((live, live_ms), (ready, ready_ms), ((metrics_reachable, parsed_metrics), metrics_ms)) =
        std::thread::scope(|scope| {
            let live = scope.spawn(|| timed(|| probe_endpoint(&probe_client, &live_url)));
            let ready = scope.spawn(|| timed(|| probe_endpoint(&probe_client, &ready_url)));
            let metrics = timed(|| scrape_metrics(&metrics_url));
            (
                join_probe(live.join(), &live_url),
                join_probe(ready.join(), &ready_url),
                metrics,
            )
        });

    let healthy = live.ok && ready.ok;
    let version = ready.version.clone().or_else(|| live.version.clone());
    let latency_ms = elapsed_ms(started);
    let status = ServiceHealthState::classify(
        live.ok,
        ready.ok,
        live_ms.max(ready_ms),
        degraded_threshold_ms,
    );
    let snapshot = ServiceHealthSnapshot {
        name: name.to_owned(),
        base_url: base_url.to_owned(),
        healthy,
        status,
        live,
        ready,
        latency_ms,
        probe_latency_ms: ProbeLatency {
            live: live_ms,
            ready: ready_ms,
            metrics: metrics_ms,
        },
        version,
        metrics_reachable,
        metrics_count: parsed_metrics.sample_count,
    };

    (snapshot, parsed_metrics)
}

fn probe_endpoint(
    client: &Result<HttpAdminClient, AdminCliError>,
    url: &str,
) -> HealthProbeOutcome {
    match client {
        Ok(client) => client.probe(url),
        Err(error) => failed_probe(error.to_string()),
    }
}

fn failed_probe(detail: String) -> HealthProbeOutcome {
    HealthProbeOutcome {
        ok: false,
        status_code: None,
        service: None,
        version: None,
        detail: Some(detail),
    }
}

fn join_probe(
    joined: std::thread::Result<(HealthProbeOutcome, u64)>,
    url: &str,
) -> (HealthProbeOutcome, u64) {
    joined.unwrap_or_else(|_| {
        tracing::error!(url, "health probe thread panicked");
        (failed_probe("health probe thread panicked".to_owned()), 0)
    })
}

fn timed<T>(probe: impl FnOnce() -> T) -> (T, u64) {
    let started = Instant::now();
    let value = probe();
    (value, elapsed_ms(started))
}

fn elapsed_ms(started: Instant) -> u64 {
    u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)
}

fn scrape_metrics(url: &str) -> (bool, ParsedMetrics) {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_millis(PROBE_TIMEOUT_MS)))
        .http_status_as_error(false)
        .max_redirects(0)
        .build()
        .into();

    let Ok(response) = agent.get(url).call() else {
        return (false, ParsedMetrics::default());
    };

    if response.status().as_u16() != 200 {
        return (false, ParsedMetrics::default());
    }

    let mut body = String::new();
    if response
        .into_body()
        .into_reader()
        .take(MAX_METRICS_BYTES)
        .read_to_string(&mut body)
        .is_err()
    {
        return (false, ParsedMetrics::default());
    }

    (true, parse_openmetrics(&body))
}

fn parse_openmetrics(body: &str) -> ParsedMetrics {
    let mut metrics = ParsedMetrics::default();

    for raw_line in body.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        let Some((series, value_str)) = split_metric_line(line) else {
            continue;
        };

        let Ok(value) = value_str.parse::<f64>() else {
            continue;
        };

        if !value.is_finite() || value < 0.0 {
            continue;
        }

        let (name, labels) = split_series_name_and_labels(series);
        if !name.starts_with("facepay_") {
            continue;
        }

        metrics.sample_count += 1;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let count = value.round() as u64;

        classify_metric(&mut metrics, name, labels, value, count);
    }

    metrics
}

fn classify_metric(
    metrics: &mut ParsedMetrics,
    name: &str,
    labels: &str,
    value: f64,
    count: u64,
) {
    if name.contains("identif") && name.ends_with("_total") {
        metrics.identifications_total = metrics.identifications_total.saturating_add(count);
        if has_label_value(labels, "matched") {
            metrics.identifications_matched = metrics.identifications_matched.saturating_add(count);
        }
    } else if name.contains("liveness") && (name.contains("refus") || labels.contains("spoof")) {
        metrics.liveness_refusals = metrics.liveness_refusals.saturating_add(count);
    } else if name.contains("payment") && name.ends_with("_total") {
        metrics.payments_total = metrics.payments_total.saturating_add(count);
        if has_label_value(labels, "approved") {
            metrics.payments_approved = metrics.payments_approved.saturating_add(count);
        } else if has_label_value(labels, "declined") {
            metrics.payments_declined = metrics.payments_declined.saturating_add(count);
        } else if has_label_value(labels, "unknown") {
            metrics.payments_unknown = metrics.payments_unknown.saturating_add(count);
        }
    } else if name.contains("payment") && name.contains("stuck") {
        metrics.payments_stuck = metrics.payments_stuck.saturating_add(count);
    } else if name.contains("audit") && name.contains("outbox") {
        metrics.audit_outbox_pending = metrics.audit_outbox_pending.saturating_add(count);
    } else if name.contains("queue_depth") || (name.contains("worker") && name.contains("queue")) {
        metrics.worker_queue_depth = metrics.worker_queue_depth.saturating_add(count);
    } else if name.contains("gateway") && name.contains("p90") {
        metrics.gateway_p90_ms = Some(value);
    }
}

/// `true` when one label of `outcome="matched",service="x"` has exactly `expected` as its value
/// (`not_matched` is not `matched`).
fn has_label_value(
    labels: &str,
    expected: &str,
) -> bool {
    labels
        .split(',')
        .filter_map(|pair| pair.split_once('='))
        .any(|(_, value)| value.trim().trim_matches('"') == expected)
}

fn split_metric_line(line: &str) -> Option<(&str, &str)> {
    let mut parts = line.split_whitespace();
    let series = parts.next()?;
    let value = parts.next()?;
    Some((series, value))
}

fn split_series_name_and_labels(series: &str) -> (&str, &str) {
    match series.split_once('{') {
        Some((name, rest)) => (name, rest.trim_end_matches('}')),
        None => (series, ""),
    }
}

fn merge_metrics(
    target: &mut ParsedMetrics,
    other: &ParsedMetrics,
) {
    target.sample_count = target.sample_count.saturating_add(other.sample_count);
    target.identifications_total = target
        .identifications_total
        .saturating_add(other.identifications_total);
    target.identifications_matched = target
        .identifications_matched
        .saturating_add(other.identifications_matched);
    target.payments_total = target.payments_total.saturating_add(other.payments_total);
    target.payments_approved = target
        .payments_approved
        .saturating_add(other.payments_approved);
    target.payments_declined = target
        .payments_declined
        .saturating_add(other.payments_declined);
    target.payments_unknown = target
        .payments_unknown
        .saturating_add(other.payments_unknown);
    target.payments_stuck = target.payments_stuck.saturating_add(other.payments_stuck);
    target.liveness_refusals = target
        .liveness_refusals
        .saturating_add(other.liveness_refusals);
    target.audit_outbox_pending = target
        .audit_outbox_pending
        .saturating_add(other.audit_outbox_pending);
    target.worker_queue_depth = target
        .worker_queue_depth
        .saturating_add(other.worker_queue_depth);
    if target.gateway_p90_ms.is_none() {
        target.gateway_p90_ms = other.gateway_p90_ms;
    }
}

#[derive(Debug, Deserialize)]
struct PrometheusAlertsEnvelope {
    data: Option<PrometheusAlertsData>,
}

#[derive(Debug, Deserialize)]
struct PrometheusAlertsData {
    #[serde(default)]
    alerts: Vec<PrometheusAlert>,
}

fn fetch_alerts_blocking(endpoint: &str) -> Option<Vec<PrometheusAlert>> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(ALERTS_TIMEOUT_SECS)))
        .http_status_as_error(false)
        .max_redirects(0)
        .build()
        .into();

    let response = agent.get(endpoint).call().ok()?;
    if response.status().as_u16() != 200 {
        return None;
    }

    let mut body = String::new();
    response
        .into_body()
        .into_reader()
        .take(MAX_ALERTS_BYTES)
        .read_to_string(&mut body)
        .ok()?;

    let parsed: PrometheusAlertsEnvelope = serde_json::from_str(&body).ok()?;
    Some(parsed.data.map_or_else(Vec::new, |data| data.alerts))
}
