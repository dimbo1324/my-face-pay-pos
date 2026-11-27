import type { LogEntry, ProcessTrace, TraceHop } from "@/api/types";

export function makeEntry(id: number, overrides: Partial<LogEntry> = {}): LogEntry {
  return {
    id,
    timestamp: "2026-11-26T12:00:00.000Z",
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
    file_path: "logs/services/gateway/gateway.2026-11-26.jsonl",
    line_number: id,
    format_id: "tracing-json",
    simulated: false,
    fields: {},
    ...overrides,
  };
}

export function makeHop(overrides: Partial<TraceHop> = {}): TraceHop {
  return {
    node: "gateway",
    service: "gateway",
    operation: "gateway::verify",
    started_at: "2026-11-26T12:00:00.000Z",
    duration_ms: 10,
    status: "ok",
    summary: "hop",
    details: {},
    ...overrides,
  };
}

export function makeTrace(overrides: Partial<ProcessTrace> = {}): ProcessTrace {
  return {
    request_id: "req-1",
    flow_kind: "payment",
    started_at: "2026-11-26T12:00:00.000Z",
    updated_at: "2026-11-26T12:00:01.000Z",
    total_duration_ms: 0,
    status: "completed",
    outcome: null,
    current_node: "gateway",
    hops: [],
    edges: [],
    ...overrides,
  };
}

export function must<T>(value: T | null | undefined): T {
  if (value === null || value === undefined) throw new Error("fixture value is missing");
  return value;
}
