import type { LogEntry, PrometheusAlert } from "@/api/types";

export const MAX_ALERT_MESSAGE = 160;

export interface AlertRow {
  id: number;
  level: "ERROR" | "WARN";
  service: string;
  time: string | null;
  message: string;
  requestId: string | null;
}

export interface PrometheusAlertRow {
  key: string;
  name: string;
  severity: string | null;
  state: string;
  summary: string | null;
  activeAt: string | null;
}

const EMPTY_JSON_FIELD = /^"?[\w.\-[\]]+"?\s*:\s*(null|""|\[\]|\{\}|false|0)\s*,?$/i;

const STRUCTURAL_JSON = /^[[\]{}(),\s]*$/;

function textOf(value: unknown): string | null {
  if (typeof value === "string") {
    const trimmed = value.trim();
    return trimmed.length > 0 ? trimmed : null;
  }
  if (typeof value === "number" && Number.isFinite(value)) return String(value);
  return null;
}

export function cleanMessage(raw: unknown, max = MAX_ALERT_MESSAGE): string | null {
  const text = textOf(raw);
  if (!text) return null;
  const collapsed = text.replace(/\s+/g, " ");
  if (EMPTY_JSON_FIELD.test(collapsed) || STRUCTURAL_JSON.test(collapsed)) return null;
  if (/^(null|undefined|none)$/i.test(collapsed)) return null;
  return collapsed.length > max ? `${collapsed.slice(0, max - 1)}…` : collapsed;
}

function normalizeLevel(level: string): AlertRow["level"] | null {
  const upper = level.toUpperCase();
  if (upper === "ERROR" || upper === "FATAL" || upper === "CRITICAL") return "ERROR";
  if (upper === "WARN" || upper === "WARNING") return "WARN";
  return null;
}

export function formatClock(ts: string | null | undefined): string | null {
  if (!ts) return null;
  const d = new Date(ts);
  if (Number.isNaN(d.getTime())) return null;
  return `${d.toISOString().slice(11, 19)} UTC`;
}

export function toAlertRow(entry: LogEntry): AlertRow | null {
  const level = normalizeLevel(entry.level);
  if (!level) return null;
  const message = cleanMessage(entry.message);
  if (!message) return null;
  return {
    id: entry.id,
    level,
    service: textOf(entry.service) ?? textOf(entry.category) ?? "unknown",
    time: formatClock(entry.timestamp),
    message,
    requestId: textOf(entry.request_id),
  };
}

export function selectRecentAlerts(entries: readonly LogEntry[], limit = 16): AlertRow[] {
  const rows: AlertRow[] = [];
  for (let i = entries.length - 1; i >= 0 && rows.length < limit; i -= 1) {
    const entry = entries[i];
    if (!entry) continue;
    const row = toAlertRow(entry);
    if (row) rows.push(row);
  }
  return rows;
}

function field(map: Record<string, unknown> | null | undefined, key: string): string | null {
  if (!map || typeof map !== "object") return null;
  return textOf(map[key]);
}

export function toPrometheusAlertRow(alert: PrometheusAlert, index: number): PrometheusAlertRow {
  const name = field(alert.labels, "alertname") ?? `alert-${index + 1}`;
  const activeAt = textOf(alert.activeAt);
  return {
    key: `${name}-${activeAt ?? index}`,
    name,
    severity: field(alert.labels, "severity"),
    state: textOf(alert.state) ?? "unknown",
    summary: cleanMessage(
      field(alert.annotations, "summary") ?? field(alert.annotations, "description"),
    ),
    activeAt,
  };
}

export function activeAlerts(alerts: readonly PrometheusAlert[] | undefined): PrometheusAlertRow[] {
  const rank = (row: PrometheusAlertRow) => (row.state.toLowerCase() === "firing" ? 0 : 1);
  return (alerts ?? [])
    .map(toPrometheusAlertRow)
    .filter((row) => row.state.toLowerCase() !== "inactive")
    .sort((a, b) => rank(a) - rank(b) || a.name.localeCompare(b.name));
}
