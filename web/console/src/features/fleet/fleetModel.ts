import type { FleetTerminalEntry, FleetTerminalStatus, LogEntry } from "@/api/types";

export type StatusFilter = "all" | FleetTerminalStatus;

export const STATUS_FILTERS: readonly StatusFilter[] = [
  "all",
  "active",
  "blocked",
  "revoked",
  "observed",
];

export function normalizeStatus(raw: string | null | undefined): FleetTerminalStatus {
  switch ((raw ?? "").trim().toLowerCase()) {
    case "active":
      return "active";
    case "blocked":
      return "blocked";
    case "revoked":
      return "revoked";
    default:
      return "observed";
  }
}

export function inferTerminalsFromEntries(entries: readonly LogEntry[]): FleetTerminalEntry[] {
  const stats = new Map<
    string,
    { entry: FleetTerminalEntry; latencySum: number; latencySamples: number }
  >();
  for (const e of entries) {
    const id = (e.fields.terminal_id ?? e.fields.device_id ?? "").trim();
    if (!id) continue;
    const isError = e.level.toUpperCase() === "ERROR";
    const duration =
      typeof e.duration_ms === "number" && Number.isFinite(e.duration_ms) ? e.duration_ms : null;
    const current = stats.get(id);
    if (current) {
      current.entry.requestsCount += 1;
      if (isError) current.entry.errorCount += 1;
      if (!current.entry.lastSeenAt || e.timestamp > current.entry.lastSeenAt) {
        current.entry.lastSeenAt = e.timestamp;
      }
      if (duration !== null) {
        current.latencySum += duration;
        current.latencySamples += 1;
      }
      continue;
    }
    stats.set(id, {
      entry: {
        id,
        tenantId: e.fields.tenant_id ?? null,
        name: e.fields.terminal_name ?? id,
        certificateFingerprint: null,
        status: "observed",
        canEnroll: null,
        createdAt: null,
        source: "logs_inferred",
        lastSeenAt: e.timestamp,
        requestsCount: 1,
        errorCount: isError ? 1 : 0,
        avgLatencyMs: null,
      },
      latencySum: duration ?? 0,
      latencySamples: duration === null ? 0 : 1,
    });
  }
  return Array.from(stats.values()).map(({ entry, latencySum, latencySamples }) => ({
    ...entry,
    avgLatencyMs: latencySamples > 0 ? Math.round(latencySum / latencySamples) : null,
  }));
}

export function filterTerminals(
  terminals: readonly FleetTerminalEntry[],
  status: StatusFilter,
  search: string,
): FleetTerminalEntry[] {
  const query = search.trim().toLowerCase();
  return terminals.filter((item) => {
    if (status !== "all" && normalizeStatus(item.status) !== status) return false;
    if (!query) return true;
    return [item.name, item.id, item.certificateFingerprint ?? "", item.tenantId ?? ""].some(
      (value) => value.toLowerCase().includes(query),
    );
  });
}

export type StatusCounts = Record<FleetTerminalStatus, number>;

export function countByStatus(terminals: readonly FleetTerminalEntry[]): StatusCounts {
  const counts: StatusCounts = { active: 0, blocked: 0, revoked: 0, observed: 0 };
  for (const item of terminals) counts[normalizeStatus(item.status)] += 1;
  return counts;
}

export type TerminalActionId = "show" | "block" | "unblock" | "revoke";

export type ActionBlocker =
  | "admin_api_missing"
  | "not_registered"
  | "invalid_id"
  | "wrong_status"
  | null;

export interface TerminalAction {
  id: TerminalActionId;
  command: string;
  mutating: boolean;
  irreversible: boolean;
  blocker: ActionBlocker;
}

const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

const ALLOWED_FROM: Record<Exclude<TerminalActionId, "show">, FleetTerminalStatus[]> = {
  block: ["active"],
  unblock: ["blocked"],
  revoke: ["active", "blocked"],
};

function tenantFlag(terminal: FleetTerminalEntry, tenantId: string | null): string {
  const tenant = (terminal.tenantId ?? tenantId ?? "").trim();
  return UUID.test(tenant) ? ` --tenant ${tenant}` : "";
}

export function terminalActions(
  terminal: FleetTerminalEntry,
  options: { adminConfigured: boolean; tenantId: string | null },
): TerminalAction[] {
  const status = normalizeStatus(terminal.status);
  const validId = UUID.test(terminal.id);
  const tenant = tenantFlag(terminal, options.tenantId);

  const blockerFor = (id: TerminalActionId): ActionBlocker => {
    if (!validId) return "invalid_id";
    if (!options.adminConfigured) return "admin_api_missing";
    if (id === "show") return null;
    if (terminal.source !== "admin_api") return "not_registered";
    return ALLOWED_FROM[id].includes(status) ? null : "wrong_status";
  };

  const mutation = (id: Exclude<TerminalActionId, "show">): TerminalAction => ({
    id,
    command: `terminals ${id} ${terminal.id}${tenant} --dry-run --reason `,
    mutating: true,
    irreversible: id === "revoke",
    blocker: blockerFor(id),
  });

  return [
    {
      id: "show",
      command: `terminals show ${terminal.id}${tenant}`,
      mutating: false,
      irreversible: false,
      blocker: blockerFor("show"),
    },
    mutation("block"),
    mutation("unblock"),
    mutation("revoke"),
  ];
}

export interface TerminalTelemetry {
  battery: string | null;
  temperature: string | null;
  freeRam: string | null;
  apkVersion: string | null;
  camera: string | null;
}

export function latestTelemetry(
  entries: readonly LogEntry[],
  terminalId: string,
): TerminalTelemetry | null {
  for (let i = entries.length - 1; i >= 0; i -= 1) {
    const e = entries[i];
    if (!e) continue;
    if (e.fields.terminal_id !== terminalId && e.fields.device_id !== terminalId) continue;
    const telemetry: TerminalTelemetry = {
      battery: e.fields.battery_pct ?? null,
      temperature: e.fields.temp_c ?? null,
      freeRam: e.fields.free_ram_mb ?? null,
      apkVersion: e.fields.apk_version ?? e.fields.app_version ?? null,
      camera: e.fields.camera_status ?? null,
    };
    if (Object.values(telemetry).some((v) => v !== null)) return telemetry;
  }
  return null;
}
