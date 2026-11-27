import type {
  HealthProbeOutcome,
  HealthServicesResponse,
  HealthSummary,
  LogEntry,
  ProcessTrace,
  ServiceHealthEntry,
  StatusResponse,
} from "@/api/types";

export function probe(ok: boolean, detail: string | null = ok ? "ok" : null): HealthProbeOutcome {
  return {
    ok,
    statusCode: ok ? 200 : null,
    service: ok ? "svc" : null,
    version: ok ? "0.1.0" : null,
    detail,
  };
}

export function serviceRow(
  name: string,
  overrides: Partial<ServiceHealthEntry> = {},
): ServiceHealthEntry {
  return {
    name,
    baseUrl: `http://127.0.0.1/${name}`,
    healthy: true,
    live: probe(true),
    ready: probe(true),
    latencyMs: 12,
    version: "0.1.0",
    metricsReachable: true,
    metricsCount: 4,
    ...overrides,
  };
}

export function summary(overrides: Partial<HealthSummary> = {}): HealthSummary {
  return {
    servicesUp: 0,
    servicesTotal: 0,
    identificationsTotal: 0,
    matchRatePct: null,
    paymentsTotal: 0,
    paymentsApproved: 0,
    paymentsDeclined: 0,
    paymentsUnknown: 0,
    paymentsStuck: 0,
    livenessRefusals: 0,
    auditOutboxPending: 0,
    workerQueueDepth: 0,
    gatewayP90Ms: null,
    ...overrides,
  };
}

export function health(
  services: ServiceHealthEntry[],
  overrides: Partial<HealthSummary> = {},
): HealthServicesResponse {
  return {
    checkedAt: "2026-11-26T21:11:05Z",
    summary: summary({
      servicesTotal: services.length,
      servicesUp: services.filter((s) => s.healthy).length,
      ...overrides,
    }),
    services,
  };
}

let nextId = 1;

export function logEntry(overrides: Partial<LogEntry> = {}): LogEntry {
  const id = overrides.id ?? nextId++;
  return {
    id,
    timestamp: "2026-11-26T21:00:00Z",
    level: "INFO",
    category: "services",
    service: "gateway",
    node: "gateway",
    target: "gateway::http",
    message: `entry ${id}`,
    request_id: null,
    span: null,
    duration_ms: null,
    decision: null,
    outcome: null,
    file_path: "out/logs/services/gateway/gateway.jsonl",
    line_number: id,
    format_id: "tracing-jsonl",
    simulated: false,
    fields: {},
    ...overrides,
  };
}

export function trace(requestId: string, overrides: Partial<ProcessTrace> = {}): ProcessTrace {
  return {
    request_id: requestId,
    flow_kind: "payment",
    started_at: "2026-11-26T21:00:00Z",
    updated_at: "2026-11-26T21:00:01Z",
    total_duration_ms: 100,
    status: "completed",
    outcome: "approved",
    current_node: "payment-adapter",
    hops: [],
    edges: [],
    ...overrides,
  };
}

export function statusResponse(overrides: Partial<StatusResponse> = {}): StatusResponse {
  return {
    enabled: true,
    log_level: { local: "all", docker: "all", local_source: "default", docker_source: "default" },
    out_directory: "C:/very/long/path/to/the/repository/out",
    categories: [],
    services: [],
    active_traces_count: 0,
    error_count: 0,
    warn_count: 0,
    total_entries: 0,
    parsers: [],
    ...overrides,
  };
}
