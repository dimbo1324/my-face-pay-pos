export interface SeverityStyle {
  bar: string;
  bg: string;
  fg: string;
}

export const LOG_CATEGORIES = [
  "all",
  "services",
  "docker",
  "admin",
  "android",
  "xtask",
  "stand",
  "tests",
  "reports",
] as const;

export const PIPELINE_SERVICES = [
  "android-pos",
  "gateway",
  "nats",
  "biometric-worker",
  "identity-service",
  "qdrant",
  "postgres",
  "payment-adapter",
  "audit-service",
  "storage",
] as const;

export const SEVERITY_OPTIONS = [
  { value: "ERROR", label: "ERROR" },
  { value: "WARN", label: "WARN+" },
  { value: "INFO", label: "INFO+" },
  { value: "DEBUG", label: "DEBUG+" },
  { value: "TRACE", label: "TRACE+" },
] as const;

export const EXPORT_FORMATS = ["jsonl", "json", "csv", "log"] as const;

export type ExportFormat = (typeof EXPORT_FORMATS)[number];

function pad(value: number, width: number): string {
  return String(value).padStart(width, "0");
}

export function formatLogTime(ts: string): string {
  const d = new Date(ts);
  if (Number.isNaN(d.getTime())) return ts.slice(11, 23) || ts;
  return `${pad(d.getHours(), 2)}:${pad(d.getMinutes(), 2)}:${pad(d.getSeconds(), 2)}.${pad(
    d.getMilliseconds(),
    3,
  )}`;
}

export function severityStyle(level: string): SeverityStyle {
  const up = level.toUpperCase();
  if (up === "ERROR" || up === "FATAL") {
    return {
      bar: "var(--status-danger)",
      bg: "var(--status-danger-bg)",
      fg: "var(--status-danger)",
    };
  }
  if (up === "WARN" || up === "WARNING") {
    return {
      bar: "var(--status-warning)",
      bg: "var(--status-warning-bg)",
      fg: "var(--status-warning)",
    };
  }
  if (up === "INFO") {
    return { bar: "var(--status-info)", bg: "var(--status-info-bg)", fg: "var(--status-info)" };
  }
  return { bar: "var(--border-strong)", bg: "var(--bg-elevated)", fg: "var(--fg-muted)" };
}

export function buildServiceOptions(knownServices: ReadonlyArray<string>): string[] {
  const set = new Set<string>(PIPELINE_SERVICES);
  for (const service of knownServices) {
    if (service) set.add(service);
  }
  return Array.from(set);
}

export function clampIndex(index: number, count: number): number {
  if (count <= 0) return -1;
  return Math.min(count - 1, Math.max(0, index));
}

export function nextRowIndex(key: string, current: number, count: number, page: number): number {
  if (count <= 0) return -1;
  const from = Math.max(0, current);
  switch (key) {
    case "ArrowDown":
      return clampIndex(from + 1, count);
    case "ArrowUp":
      return clampIndex(from - 1, count);
    case "PageDown":
      return clampIndex(from + page, count);
    case "PageUp":
      return clampIndex(from - page, count);
    case "Home":
      return 0;
    case "End":
      return count - 1;
    default:
      return current;
  }
}
