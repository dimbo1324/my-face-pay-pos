import type { HealthProbeOutcome, ServiceHealthEntry } from "@/api/types";

export const SLOW_PROBE_MS = 1000;

export type ServiceState = "healthy" | "degraded" | "down";

export type ProbeState = "ok" | "failed";

export type DegradationReason = "not_ready" | "slow" | "metrics_unreachable";

export interface ServiceClassification {
  state: ServiceState;
  live: ProbeState;
  ready: ProbeState;
  reasons: DegradationReason[];
  liveDetail: string | null;
  readyDetail: string | null;
  latencyMs: number | null;
}

function probeOk(probe: HealthProbeOutcome | null | undefined): boolean {
  if (!probe || typeof probe !== "object") return false;
  if (probe.ok !== true) return false;
  return probe.statusCode === null || probe.statusCode === undefined
    ? true
    : probe.statusCode >= 200 && probe.statusCode < 300;
}

function probeDetail(probe: HealthProbeOutcome | null | undefined): string | null {
  if (!probe || typeof probe !== "object") return null;
  const detail = typeof probe.detail === "string" ? probe.detail.trim() : "";
  if (detail) return detail;
  return typeof probe.statusCode === "number" ? `HTTP ${probe.statusCode}` : null;
}

export function classifyService(
  entry: ServiceHealthEntry,
  slowThresholdMs = SLOW_PROBE_MS,
): ServiceClassification {
  const live = probeOk(entry.live);
  const ready = probeOk(entry.ready);
  const latencyMs =
    Number.isFinite(entry.latencyMs) && entry.latencyMs >= 0 ? entry.latencyMs : null;

  const reasons: DegradationReason[] = [];
  if (live && !ready) reasons.push("not_ready");
  if (live && latencyMs !== null && latencyMs > slowThresholdMs) reasons.push("slow");

  let state: ServiceState = "healthy";
  if (!live) state = "down";
  else if (reasons.length > 0) state = "degraded";

  if (state !== "down" && entry.metricsReachable === false && entry.metricsCount === 0) {
    reasons.push("metrics_unreachable");
  }

  return {
    state,
    live: live ? "ok" : "failed",
    ready: ready ? "ok" : "failed",
    reasons,
    liveDetail: probeDetail(entry.live),
    readyDetail: probeDetail(entry.ready),
    latencyMs,
  };
}

const STATE_ORDER: Record<ServiceState, number> = { down: 0, degraded: 1, healthy: 2 };

export function sortServicesBySeverity(
  rows: readonly ServiceHealthEntry[],
): Array<{ entry: ServiceHealthEntry; health: ServiceClassification }> {
  return rows
    .map((entry) => ({ entry, health: classifyService(entry) }))
    .sort(
      (a, b) =>
        STATE_ORDER[a.health.state] - STATE_ORDER[b.health.state] ||
        a.entry.name.localeCompare(b.entry.name),
    );
}
