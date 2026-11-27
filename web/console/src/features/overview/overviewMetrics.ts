import type {
  HealthServicesResponse,
  LogEntry,
  ProcessTrace,
  ServiceHealthEntry,
  StatusResponse,
} from "@/api/types";
import { classifyService } from "./serviceHealth";

export interface Ratio {
  numerator: number;
  denominator: number;
  pct: number | null;
}

export const NO_DATA = "—";

export function ratio(numerator: number, denominator: number): Ratio {
  const valid =
    Number.isFinite(numerator) &&
    Number.isFinite(denominator) &&
    denominator > 0 &&
    numerator >= 0 &&
    numerator <= denominator;
  return {
    numerator,
    denominator,
    pct: valid ? (numerator / denominator) * 100 : null,
  };
}

export function formatPercent(pct: number | null | undefined): string {
  if (pct === null || pct === undefined || !Number.isFinite(pct)) return NO_DATA;
  return `${Math.round(Math.max(0, Math.min(100, pct)))}%`;
}

export function formatMs(ms: number | null | undefined): string {
  if (ms === null || ms === undefined || !Number.isFinite(ms) || ms < 0) return NO_DATA;
  if (ms >= 10_000) return `${(ms / 1000).toFixed(1)} s`;
  return `${Math.round(ms)} ms`;
}

export function percentile(values: readonly number[], p: number): number | null {
  const sorted = values.filter((v) => Number.isFinite(v) && v >= 0).sort((a, b) => a - b);
  if (sorted.length === 0) return null;
  const rank = Math.ceil((p / 100) * sorted.length) - 1;
  return sorted[Math.min(sorted.length - 1, Math.max(0, rank))] ?? null;
}

export interface OverviewInputs {
  status: StatusResponse | null;
  healthServices: HealthServicesResponse | null;
  traces: readonly ProcessTrace[];
  entries: readonly LogEntry[];
}

export interface OverviewMetrics {
  services: Ratio;
  servicesDegraded: number;
  probed: boolean;
  p90LatencyMs: number | null;
  p90Source: "gateway" | "traces" | null;
  payments: Ratio;
  paymentsStuck: number;
  paymentsSource: "metrics" | "traces" | null;
  match: Ratio;
  matchPct: number | null;
  matchSource: "metrics" | "logs" | null;
  livenessRefusals: number;
  errorCount: number;
  warnCount: number;
  traceCount: number;
}

const APPROVED_OUTCOMES = new Set(["approved", "approve", "ok", "success", "succeeded"]);

const IN_FLIGHT_STATES = new Set(["in_progress", "pending", "running"]);

function isPaymentTrace(trace: ProcessTrace): boolean {
  return trace.flow_kind.toLowerCase().includes("pay");
}

function traceOutcome(trace: ProcessTrace): string {
  return (trace.outcome ?? trace.status).toLowerCase();
}

function paymentRatio(
  health: HealthServicesResponse | null,
  traces: readonly ProcessTrace[],
): Pick<OverviewMetrics, "payments" | "paymentsStuck" | "paymentsSource"> {
  const summary = health?.summary;
  if (summary && summary.paymentsTotal > 0) {
    return {
      payments: ratio(summary.paymentsApproved, summary.paymentsTotal),
      paymentsStuck: summary.paymentsStuck,
      paymentsSource: "metrics",
    };
  }
  const paymentTraces = traces.filter(isPaymentTrace);
  const settled = paymentTraces.filter((t) => !IN_FLIGHT_STATES.has(t.status.toLowerCase()));
  const approved = settled.filter((t) => APPROVED_OUTCOMES.has(traceOutcome(t))).length;
  return {
    payments: ratio(approved, settled.length),
    paymentsStuck: paymentTraces.length - settled.length,
    paymentsSource: paymentTraces.length > 0 ? "traces" : null,
  };
}

function matchRatio(
  health: HealthServicesResponse | null,
  entries: readonly LogEntry[],
): Pick<OverviewMetrics, "match" | "matchPct" | "matchSource"> {
  const summary = health?.summary;
  if (summary && summary.identificationsTotal > 0 && summary.matchRatePct !== null) {
    const pct = Number.isFinite(summary.matchRatePct) ? summary.matchRatePct : null;
    return {
      match: {
        numerator: pct === null ? 0 : Math.round((pct / 100) * summary.identificationsTotal),
        denominator: summary.identificationsTotal,
        pct,
      },
      matchPct: pct,
      matchSource: "metrics",
    };
  }
  const decisions = entries.filter((e) => Boolean(e.decision));
  const matched = decisions.filter((e) => e.decision?.toLowerCase() === "matched").length;
  const match = ratio(matched, decisions.length);
  return {
    match,
    matchPct: match.pct,
    matchSource: decisions.length > 0 ? "logs" : null,
  };
}

function isLivenessRefusal(entry: LogEntry): boolean {
  const text = `${entry.decision ?? ""} ${entry.outcome ?? ""}`.toLowerCase();
  return text.includes("spoof") || text.includes("liveness_fail");
}

export function computeOverviewMetrics(input: OverviewInputs): OverviewMetrics {
  const { status, healthServices, traces, entries } = input;
  const rows: readonly ServiceHealthEntry[] = healthServices?.services ?? [];
  const states = rows.map((row) => classifyService(row).state);
  const healthy = states.filter((s) => s === "healthy").length;
  const degraded = states.filter((s) => s === "degraded").length;

  const gatewayP90 = healthServices?.summary.gatewayP90Ms ?? null;
  const traceP90 = percentile(
    traces.map((t) => t.total_duration_ms).filter((d) => d > 0),
    90,
  );
  const p90LatencyMs = gatewayP90 ?? traceP90;
  const p90Source = gatewayP90 !== null ? "gateway" : traceP90 !== null ? "traces" : null;

  const summaryRefusals = healthServices?.summary.livenessRefusals ?? 0;

  return {
    services: ratio(healthy, rows.length),
    servicesDegraded: degraded,
    probed: healthServices !== null,
    p90LatencyMs,
    p90Source,
    ...paymentRatio(healthServices, traces),
    ...matchRatio(healthServices, entries),
    livenessRefusals:
      summaryRefusals > 0 ? summaryRefusals : entries.filter(isLivenessRefusal).length,
    errorCount: status?.error_count ?? entries.filter((e) => e.level === "ERROR").length,
    warnCount: status?.warn_count ?? entries.filter((e) => e.level === "WARN").length,
    traceCount: traces.length,
  };
}

export interface SeriesData {
  labels: string[];
  latency: number[];
}

function shortTime(ts: string): string {
  const d = new Date(ts);
  if (Number.isNaN(d.getTime())) return "";
  return d.toISOString().slice(11, 19);
}

export function traceSeries(traces: readonly ProcessTrace[], limit = 12): SeriesData {
  const recent = [...traces]
    .filter((t) => Number.isFinite(t.total_duration_ms) && t.total_duration_ms >= 0)
    .sort((a, b) => a.updated_at.localeCompare(b.updated_at))
    .slice(-limit);
  if (recent.length < 2) return { labels: [], latency: [] };
  return {
    labels: recent.map((t) => shortTime(t.updated_at)),
    latency: recent.map((t) => t.total_duration_ms),
  };
}

export function fillTemplate(template: string, values: Record<string, string | number>): string {
  return template.replace(/\{(\w+)\}/g, (match, key: string) =>
    key in values ? String(values[key]) : match,
  );
}
