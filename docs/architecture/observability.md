# Observability — Metrics, Dashboards and Alerts

Every service serves `GET /metrics` (OpenMetrics text, scraped by Prometheus) on its health
listener (`FACEPAY_HEALTH__BIND_ADDRESS`, container port 8080), next to `/health/live` and
`/health/ready`. That listener is separate from the terminal (mTLS) and bank listeners and is
internal: it must never be exposed to terminals or the bank. The secure overlay publishes it on
`127.0.0.1` only.

## Rules

- Metrics are built through typed facades (`facepay_platform::metrics`, one metrics struct per
  service); label values are `&'static str` chosen in code, so cardinality is bounded.
- No user id, terminal id or fingerprint, tenant id, request id, payment id, amount, IP, name,
  score or biometric value is ever a label or a value. Tests scrape `/metrics` after a journey and
  assert that none of these appear.
- Library: `prometheus-client` (Apache-2.0 OR MIT, maintained by the Prometheus project).

## Metrics (prefix `facepay_`)

- gateway: `gateway_http_requests_total{route,status_class}`,
  `gateway_http_request_duration_seconds{route}`, `gateway_request_timeouts_total` (408),
  `gateway_admission_refusals_total{reason}`, `gateway_identifications_total{outcome}`,
  `gateway_payments_total{status}`, `gateway_decision_refusals_total{reason}`.
- gateway TLS: `gateway_tls_handshake_failures_total{listener,reason}`,
  `gateway_tls_connection_cap_reached_total`,
  `gateway_tls_connections_closed_total{reason=idle|max_age}`, `gateway_tls_connections_open`.
- gateway audit: `gateway_audit_outbox_pending`, `gateway_audit_outbox_oldest_age_seconds`,
  `gateway_audit_outbox_dead_lettered`, `gateway_audit_publish_failures_total`.
- biometric-worker: `worker_liveness_refusals_total{verdict}`,
  `worker_quality_refusals_total{reason}`,
  `worker_photo_queue_refusals_total{reason=full|timeout}`, `worker_photo_queue_depth`,
  `worker_inference_duration_seconds{step}`, and the model slot gate (D-47):
  `worker_inference_limit`, `worker_inference_in_flight`, `worker_inference_queue_depth`,
  `worker_inference_refusals_total{reason=full|timeout}`, `worker_inference_wait_seconds`,
  `worker_inference_limit_changes_total{direction=up|down}`; what the worker measured at
  start and aims at: `worker_calibration_alone_milliseconds`,
  `worker_calibration_loaded_milliseconds`, `worker_inference_target_milliseconds`.
- every service: `machine_cpus`, `machine_memory_bytes` (what the service read of its
  machine at start, after container limits).
- identity-service: `identity_answers_total{operation,outcome,decision}`,
  `identity_duration_seconds{operation}`.
- payment-adapter: `payment_transitions_total{from,to}`, `payments_stuck{status}`,
  `payments_stuck_check_failures_total`, `payment_reconciler_results_total{result}`,
  `payment_processor_duration_seconds{operation,verdict}`.
- audit-service: `audit_events_stored_total{kind}`, `audit_store_failures_total`,
  `audit_events_dropped_total`.
- every service that serves NATS subjects: `nats_handler_saturations_total{subject}`,
  `nats_handlers_in_flight{subject}`.

`payments_stuck` counts payments unchanged in `pending`, `unknown` or `void_unknown` for longer
than the reconciler grace; it is refreshed every minute whether or not the reconciler is on.

## Prometheus and Grafana

`deploy/observability/prometheus.yml` scrapes the five services on `<service>:8080`;
`alerts.yml` holds the rules, `alerts_test.yml` their promtool unit tests. Grafana provisions
the datasource and four dashboards (gateway, payments, biometrics, audit and outbox) from
`deploy/observability/grafana/provisioning/`.

Alerts: service down; payments stuck for 10 minutes (and an unreadable stuck count); `unknown`
sale rate above 5%; audit outbox older than 30 minutes (and dead letters, audit store
failures); liveness refusal spike; terminal mTLS failure spike; connection cap reached and 408
timeouts (B6); photo queue refusals and NATS handler saturation (E4); the biometric worker
shedding load because its model slots are busy (`FacepayBiometricWorkerShedding`: the server
is short of compute, add a worker or a stronger machine). Thresholds are starting
values. Alertmanager routing is not configured.

Check with `promtool` from the `prom/prometheus:v3.16.0` image: `check config` on
`prometheus.yml` and `test rules` on `alerts_test.yml`, with `deploy/observability` mounted at
`/etc/prometheus`.
