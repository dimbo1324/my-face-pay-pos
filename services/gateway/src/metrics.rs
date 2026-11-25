//! What the gateway reports to Prometheus. Every label value is a constant of this module or
//! a wire name the code already fixes; nothing a terminal sends becomes a label.

use crate::audit_outbox::DrainReport;
use crate::shared::DECISION_AMBIGUOUS;
use crate::shared::DECISION_MATCHED;
use crate::shared::DECISION_NOT_FOUND;
use crate::shared::PAYMENT_STATUS_APPROVED;
use crate::shared::PAYMENT_STATUS_DECLINED;
use crate::shared::PAYMENT_STATUS_UNKNOWN;
use crate::shared::ROUTE_ENROLLMENTS;
use crate::shared::ROUTE_HEALTH;
use crate::shared::ROUTE_IDENTIFICATIONS;
use crate::shared::ROUTE_PAYMENTS;
use crate::shared::ROUTE_PAYMENTS_PREFIX;
use crate::shared::ROUTE_USERS_PREFIX;
use crate::shared::ROUTE_VOID_SUFFIX;
use axum::http::StatusCode;
use facepay_platform::MetricsRegistry;
use facepay_platform::metrics::Counter;
use facepay_platform::metrics::CounterVec;
use facepay_platform::metrics::Gauge;
use facepay_platform::metrics::GaugeVec;
use facepay_platform::metrics::LatencyHistogramVec;
use std::sync::Arc;
use std::time::Duration;

/// The terminal API routes as metric labels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Route {
    Identify,
    Enroll,
    Pay,
    Void,
    Erase,
    Health,
    ExchangeRates,
    Other,
}

/// The gateway's terminal-side metrics. Cloning shares the series.
#[derive(Debug, Clone)]
pub struct GatewayMetrics {
    requests: CounterVec<2>,
    latency: LatencyHistogramVec<1>,
    request_timeouts: Counter,
    admission_refusals: CounterVec<1>,
    identifications: CounterVec<1>,
    payments: CounterVec<1>,
    decision_refusals: CounterVec<1>,
    audit_publish_failures: Counter,
    tls: TlsMetrics,
    outbox: OutboxMetrics,
}

/// Connection-level events of a TLS listener (B6), labelled by the listener's role.
#[derive(Debug, Clone)]
pub(crate) struct TlsMetrics {
    listener: &'static str,
    series: Arc<TlsSeries>,
}

#[derive(Debug)]
struct TlsSeries {
    handshake_failures: CounterVec<2>,
    connection_cap_reached: CounterVec<1>,
    connections_closed: CounterVec<2>,
    connections_open: GaugeVec<1>,
}

/// Why a TLS handshake did not produce a usable connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HandshakeFailure {
    Error,
    Timeout,
    NoClientCertificate,
}

/// Why the gateway closed an established TLS connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConnectionClose {
    Idle,
    MaxAge,
}

/// The state of the audit outbox after a drain pass.
#[derive(Debug, Clone)]
pub(crate) struct OutboxMetrics {
    pending: Gauge,
    oldest_age: Gauge,
    dead: Gauge,
}

impl Route {
    /// Classifies a request path without allocating; an unknown path is `Other`.
    pub(crate) fn of(path: &str) -> Self {
        match path {
            ROUTE_IDENTIFICATIONS => Self::Identify,
            ROUTE_ENROLLMENTS => Self::Enroll,
            ROUTE_PAYMENTS => Self::Pay,
            ROUTE_HEALTH => Self::Health,
            crate::exchange_rates::ROUTE => Self::ExchangeRates,
            _ if path.starts_with(ROUTE_PAYMENTS_PREFIX) && path.ends_with(ROUTE_VOID_SUFFIX) => {
                Self::Void
            }
            _ if path.starts_with(ROUTE_USERS_PREFIX) => Self::Erase,
            _ => Self::Other,
        }
    }

    const fn label(self) -> &'static str {
        match self {
            Self::Identify => "identify",
            Self::Enroll => "enroll",
            Self::Pay => "pay",
            Self::Void => "void",
            Self::Erase => "erase",
            Self::Health => "health",
            Self::ExchangeRates => "exchange_rates",
            Self::Other => "other",
        }
    }
}

impl GatewayMetrics {
    pub fn new(registry: &MetricsRegistry) -> Self {
        Self {
            requests: registry.counter_vec(
                "gateway_http_requests",
                "Terminal API requests by route and status class",
                ["route", "status_class"],
            ),
            latency: registry.latency_vec(
                "gateway_http_request_duration_seconds",
                "Terminal API request latency by route",
                ["route"],
            ),
            request_timeouts: registry.counter(
                "gateway_request_timeouts",
                "Terminal requests answered 408 because they exceeded the request timeout (B6)",
            ),
            admission_refusals: registry.counter_vec(
                "gateway_admission_refusals",
                "Terminal requests refused before any work by reason (forbidden, replay, rate_limited)",
                ["reason"],
            ),
            identifications: registry.counter_vec(
                "gateway_identifications",
                "Identification answers by outcome (matched, not_found, ambiguous, refused)",
                ["outcome"],
            ),
            payments: registry.counter_vec(
                "gateway_payments",
                "Sale answers given to terminals by status (approved, declined, unknown)",
                ["status"],
            ),
            decision_refusals: registry.counter_vec(
                "gateway_decision_refusals",
                "Payments refused because the identification decision could not pay, by reason",
                ["reason"],
            ),
            audit_publish_failures: registry.counter(
                "gateway_audit_publish_failures",
                "Audit events the audit stream did not acknowledge after every attempt",
            ),
            tls: TlsMetrics::new(registry, "terminal"),
            outbox: OutboxMetrics::new(registry),
        }
    }

    /// Metrics nobody scrapes, for a service assembled without a registry (tests, tools).
    pub(crate) fn detached() -> Self {
        Self::new(&MetricsRegistry::new())
    }

    pub(crate) fn request_finished(
        &self,
        route: Route,
        status: u16,
        elapsed: Duration,
    ) {
        self.requests
            .inc([route.label(), Self::status_class(status)]);
        self.latency.observe([route.label()], elapsed);

        if status == StatusCode::REQUEST_TIMEOUT.as_u16() {
            self.request_timeouts.inc();
        }
    }

    pub(crate) fn admission_refused(
        &self,
        reason: &'static str,
    ) {
        self.admission_refusals.inc([reason]);
    }

    /// Records an identification answer by its wire decision name; the refusals
    /// (`liveness_failed`, `quality_rejected`, `model_incompatible`) count as `refused`.
    pub(crate) fn identified(
        &self,
        decision: &'static str,
    ) {
        let outcome = match decision {
            DECISION_MATCHED | DECISION_NOT_FOUND | DECISION_AMBIGUOUS => decision,
            _ => "refused",
        };

        self.identifications.inc([outcome]);
    }

    /// Records the status of a sale answer; anything but `approved` or `declined` counts as
    /// `unknown`, which is what the terminal must treat it as.
    pub(crate) fn paid(
        &self,
        status: &'static str,
    ) {
        let status = match status {
            PAYMENT_STATUS_APPROVED | PAYMENT_STATUS_DECLINED => status,
            _ => PAYMENT_STATUS_UNKNOWN,
        };

        self.payments.inc([status]);
    }

    pub(crate) fn decision_refused(
        &self,
        reason: &'static str,
    ) {
        self.decision_refusals.inc([reason]);
    }

    pub(crate) fn audit_publish_failed(&self) {
        self.audit_publish_failures.inc();
    }

    pub(crate) fn tls(&self) -> TlsMetrics {
        self.tls.clone()
    }

    pub(crate) fn outbox(&self) -> OutboxMetrics {
        self.outbox.clone()
    }

    const fn status_class(status: u16) -> &'static str {
        match status {
            100..=199 => "1xx",
            200..=299 => "2xx",
            300..=399 => "3xx",
            400..=499 => "4xx",
            _ => "5xx",
        }
    }
}

impl TlsMetrics {
    pub(crate) fn new(
        registry: &MetricsRegistry,
        listener: &'static str,
    ) -> Self {
        let series = TlsSeries {
            handshake_failures: registry.counter_vec(
                "gateway_tls_handshake_failures",
                "TLS handshakes that failed, timed out or ended without a client certificate",
                ["listener", "reason"],
            ),
            connection_cap_reached: registry.counter_vec(
                "gateway_tls_connection_cap_reached",
                "Accepts that had to wait because the listener held its maximum of connections",
                ["listener"],
            ),
            connections_closed: registry.counter_vec(
                "gateway_tls_connections_closed",
                "Connections the gateway closed by its idle timeout or maximum age",
                ["listener", "reason"],
            ),
            connections_open: registry.gauge_vec(
                "gateway_tls_connections_open",
                "Established TLS connections open now",
                ["listener"],
            ),
        };

        Self {
            listener,
            series: Arc::new(series),
        }
    }

    /// Metrics nobody scrapes, for a listener built without a registry.
    pub(crate) fn detached(listener: &'static str) -> Self {
        Self::new(&MetricsRegistry::new(), listener)
    }

    pub(crate) fn handshake_failed(
        &self,
        failure: HandshakeFailure,
    ) {
        let reason = match failure {
            HandshakeFailure::Error => "error",
            HandshakeFailure::Timeout => "timeout",
            HandshakeFailure::NoClientCertificate => "no_client_certificate",
        };

        self.series.handshake_failures.inc([self.listener, reason]);
    }

    pub(crate) fn connection_cap_reached(&self) {
        self.series.connection_cap_reached.inc([self.listener]);
    }

    pub(crate) fn connection_opened(&self) {
        self.series.connections_open.inc([self.listener]);
    }

    pub(crate) fn connection_released(&self) {
        self.series.connections_open.dec([self.listener]);
    }

    pub(crate) fn connection_closed(
        &self,
        close: ConnectionClose,
    ) {
        let reason = match close {
            ConnectionClose::Idle => "idle",
            ConnectionClose::MaxAge => "max_age",
        };

        self.series.connections_closed.inc([self.listener, reason]);
    }
}

impl OutboxMetrics {
    fn new(registry: &MetricsRegistry) -> Self {
        Self {
            pending: registry.gauge(
                "gateway_audit_outbox_pending",
                "Audit events waiting in the outbox after the last drain pass",
            ),
            oldest_age: registry.gauge(
                "gateway_audit_outbox_oldest_age_seconds",
                "Age of the oldest audit event waiting in the outbox (0 when it is empty)",
            ),
            dead: registry.gauge(
                "gateway_audit_outbox_dead_lettered",
                "Outbox entries set aside for an operator because they do not decode",
            ),
        }
    }

    pub(crate) fn detached() -> Self {
        Self::new(&MetricsRegistry::new())
    }

    pub(crate) fn drained(
        &self,
        report: &DrainReport,
    ) {
        if report.unreadable {
            return;
        }

        self.pending.set_count(report.pending);
        self.dead.set_count(report.dead);
        self.oldest_age.set(
            report
                .oldest_age_seconds
                .filter(|_| report.pending > 0)
                .unwrap_or(0)
                .max(0),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_and_outcomes_map_to_fixed_labels() {
        facepay_platform::testing::TestLogging::install(env!("CARGO_CRATE_NAME"));

        let registry = MetricsRegistry::new();
        let metrics = GatewayMetrics::new(&registry);

        metrics.request_finished(
            Route::of("/api/v1/payments/5b0c/void"),
            200,
            Duration::from_millis(5),
        );
        metrics.request_finished(
            Route::of("/api/v1/users/5b0c"),
            408,
            Duration::from_secs(60),
        );
        metrics.request_finished(Route::of("/etc/passwd"), 404, Duration::ZERO);
        metrics.identified("liveness_failed");
        metrics.paid("pending");

        let text = registry.render().unwrap();

        assert!(
            text.contains(r#"route="void",status_class="2xx""#),
            "{text}"
        );
        assert!(text.contains(r#"route="erase",status_class="4xx""#));
        assert!(text.contains(r#"route="other",status_class="4xx""#));
        assert!(text.contains("facepay_gateway_request_timeouts_total 1"));
        assert!(text.contains(r#"facepay_gateway_identifications_total{outcome="refused"} 1"#));
        assert!(text.contains(r#"facepay_gateway_payments_total{status="unknown"} 1"#));
        assert!(!text.contains("5b0c"), "no path parameter becomes a label");
    }
}
