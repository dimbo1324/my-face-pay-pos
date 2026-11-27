import type { ProcessTrace, TraceHop } from "@/api/types";

export const UNKNOWN_HOP_DURATION_MS = 5;
export const MIN_BAR_WIDTH_PCT = 2;

export type WaterfallTimeBase = "timestamps" | "sequential";

export interface WaterfallRow {
  hop: TraceHop;
  offsetMs: number;
  durationMs: number;
  measured: boolean;
  leftPct: number;
  widthPct: number;
}

export interface Waterfall {
  rows: WaterfallRow[];
  spanMs: number;
  timeBase: WaterfallTimeBase;
}

function parseInstant(value: string): number | null {
  const ms = Date.parse(value);
  return Number.isFinite(ms) ? ms : null;
}

function hopDuration(hop: TraceHop): { durationMs: number; measured: boolean } {
  if (hop.duration_ms !== null && Number.isFinite(hop.duration_ms) && hop.duration_ms >= 0) {
    return { durationMs: hop.duration_ms, measured: true };
  }
  return { durationMs: UNKNOWN_HOP_DURATION_MS, measured: false };
}

function timestampOffsets(trace: ProcessTrace): number[] | null {
  const start = parseInstant(trace.started_at);
  if (start === null) return null;
  const offsets: number[] = [];
  for (const hop of trace.hops) {
    const at = parseInstant(hop.started_at);
    if (at === null) return null;
    offsets.push(Math.max(0, at - start));
  }
  return offsets.some((offset) => offset > 0) ? offsets : null;
}

function sequentialOffsets(durations: ReadonlyArray<number>): number[] {
  const offsets: number[] = [];
  let cursor = 0;
  for (const duration of durations) {
    offsets.push(cursor);
    cursor += duration;
  }
  return offsets;
}

export function computeWaterfall(trace: ProcessTrace): Waterfall {
  const durations = trace.hops.map(hopDuration);
  const fromTimestamps = timestampOffsets(trace);
  const offsets = fromTimestamps ?? sequentialOffsets(durations.map((d) => d.durationMs));

  let spanMs = Math.max(0, trace.total_duration_ms);
  offsets.forEach((offset, index) => {
    spanMs = Math.max(spanMs, offset + (durations[index]?.durationMs ?? 0));
  });
  spanMs = Math.max(1, spanMs);

  const rows = trace.hops.map((hop, index) => {
    const offsetMs = offsets[index] ?? 0;
    const { durationMs, measured } = durations[index] ?? hopDuration(hop);
    const widthPct = Math.min(100, Math.max(MIN_BAR_WIDTH_PCT, (durationMs / spanMs) * 100));
    const leftPct = Math.min(100 - widthPct, Math.max(0, (offsetMs / spanMs) * 100));
    return { hop, offsetMs, durationMs, measured, leftPct, widthPct };
  });

  return { rows, spanMs, timeBase: fromTimestamps ? "timestamps" : "sequential" };
}

export function filterTraces(traces: ReadonlyArray<ProcessTrace>, query: string): ProcessTrace[] {
  const q = query.trim().toLowerCase();
  const newestFirst = [...traces].reverse();
  if (!q) return newestFirst;
  return newestFirst.filter(
    (trace) =>
      trace.request_id.toLowerCase().includes(q) ||
      trace.flow_kind.toLowerCase().includes(q) ||
      (trace.outcome ?? "").toLowerCase().includes(q) ||
      trace.hops.some(
        (hop) => hop.service.toLowerCase().includes(q) || hop.node.toLowerCase().includes(q),
      ),
  );
}

export function traceStatusColor(status: string): string {
  const s = status.toLowerCase();
  if (["ok", "completed", "matched", "approved", "healthy", "success"].includes(s)) {
    return "var(--status-success)";
  }
  if (["warn", "warning", "degraded", "declined"].includes(s)) {
    return "var(--status-warning)";
  }
  if (["error", "failed", "blocked", "spoof", "rejected"].includes(s)) {
    return "var(--status-danger)";
  }
  return "var(--status-info)";
}
