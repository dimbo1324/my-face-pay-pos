import { describe, expect, it } from "vitest";
import type { FleetTerminalEntry } from "@/api/types";
import { logEntry } from "@/features/overview/fixtures";
import {
  countByStatus,
  filterTerminals,
  inferTerminalsFromEntries,
  latestTelemetry,
  normalizeStatus,
  terminalActions,
} from "./fleetModel";

const TENANT = "11111111-2222-4333-8444-555555555555";
const TERMINAL = "aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee";

function terminal(overrides: Partial<FleetTerminalEntry> = {}): FleetTerminalEntry {
  return {
    id: TERMINAL,
    tenantId: TENANT,
    name: "POS Front Desk",
    certificateFingerprint: "ab".repeat(32),
    status: "active",
    canEnroll: true,
    createdAt: "2026-11-01T10:00:00Z",
    source: "admin_api",
    lastSeenAt: "2026-11-26T21:00:00Z",
    requestsCount: 12,
    errorCount: 1,
    avgLatencyMs: 140,
    ...overrides,
  };
}

describe("normalizeStatus", () => {
  it("maps known statuses case-insensitively and anything else to observed", () => {
    expect(normalizeStatus("ACTIVE")).toBe("active");
    expect(normalizeStatus(" blocked ")).toBe("blocked");
    expect(normalizeStatus("revoked")).toBe("revoked");
    expect(normalizeStatus("suspended")).toBe("observed");
    expect(normalizeStatus(null)).toBe("observed");
  });
});

describe("inferTerminalsFromEntries", () => {
  it("aggregates traffic per terminal from structured fields", () => {
    const entries = [
      logEntry({ fields: { terminal_id: "t-1" }, duration_ms: 100 }),
      logEntry({
        fields: { terminal_id: "t-1" },
        level: "ERROR",
        duration_ms: 300,
        timestamp: "2026-11-26T22:00:00Z",
      }),
      logEntry({ fields: { device_id: "t-2", terminal_name: "Kiosk" } }),
      logEntry({ fields: {} }),
    ];
    const terminals = inferTerminalsFromEntries(entries);

    expect(terminals).toHaveLength(2);
    const first = terminals.find((t) => t.id === "t-1");
    expect(first).toMatchObject({
      requestsCount: 2,
      errorCount: 1,
      avgLatencyMs: 200,
      lastSeenAt: "2026-11-26T22:00:00Z",
      status: "observed",
      source: "logs_inferred",
      canEnroll: null,
      certificateFingerprint: null,
    });
    expect(terminals.find((t) => t.id === "t-2")?.name).toBe("Kiosk");
  });

  it("does not match terminal ids appearing only in free text", () => {
    expect(inferTerminalsFromEntries([logEntry({ message: "terminal_id=t-9" })])).toEqual([]);
  });
});

describe("filterTerminals and countByStatus", () => {
  const list = [
    terminal({ id: "1", name: "Front", status: "active" }),
    terminal({ id: "2", name: "Back", status: "blocked", certificateFingerprint: "cafe" }),
    terminal({ id: "3", name: "Old", status: "revoked", tenantId: null }),
    terminal({ id: "4", name: "Seen", status: "observed", source: "logs_inferred" }),
  ];

  it("filters by status", () => {
    expect(filterTerminals(list, "blocked", "").map((t) => t.id)).toEqual(["2"]);
    expect(filterTerminals(list, "all", "")).toHaveLength(4);
  });

  it("searches name, id and fingerprint case-insensitively", () => {
    expect(filterTerminals(list, "all", "FRONT").map((t) => t.id)).toEqual(["1"]);
    expect(filterTerminals(list, "all", "CAFE").map((t) => t.id)).toEqual(["2"]);
    expect(filterTerminals(list, "active", "back")).toEqual([]);
  });

  it("counts statuses", () => {
    expect(countByStatus(list)).toEqual({ active: 1, blocked: 1, revoked: 1, observed: 1 });
  });
});

describe("terminalActions", () => {
  const byId = (actions: ReturnType<typeof terminalActions>) =>
    Object.fromEntries(actions.map((a) => [a.id, a]));

  it("prefills mutations as dry runs with a tenant and an empty reason, never --yes", () => {
    const actions = byId(terminalActions(terminal(), { adminConfigured: true, tenantId: null }));

    expect(actions.show?.command).toBe(`terminals show ${TERMINAL} --tenant ${TENANT}`);
    expect(actions.block?.command).toBe(
      `terminals block ${TERMINAL} --tenant ${TENANT} --dry-run --reason `,
    );
    for (const action of Object.values(actions)) {
      expect(action.command).not.toContain("--yes");
    }
    expect(actions.revoke?.irreversible).toBe(true);
    expect(actions.block?.mutating).toBe(true);
    expect(actions.show?.mutating).toBe(false);
  });

  it("enables only transitions allowed from the current status", () => {
    const active = byId(terminalActions(terminal(), { adminConfigured: true, tenantId: null }));
    expect(active.block?.blocker).toBeNull();
    expect(active.unblock?.blocker).toBe("wrong_status");
    expect(active.revoke?.blocker).toBeNull();

    const revoked = byId(
      terminalActions(terminal({ status: "revoked" }), { adminConfigured: true, tenantId: null }),
    );
    expect(revoked.block?.blocker).toBe("wrong_status");
    expect(revoked.revoke?.blocker).toBe("wrong_status");
  });

  it("disables everything without the admin API", () => {
    const actions = terminalActions(terminal(), { adminConfigured: false, tenantId: null });
    expect(actions.every((a) => a.blocker === "admin_api_missing")).toBe(true);
  });

  it("refuses mutations on log-inferred terminals", () => {
    const actions = byId(
      terminalActions(terminal({ source: "logs_inferred", status: "observed" }), {
        adminConfigured: true,
        tenantId: null,
      }),
    );
    expect(actions.show?.blocker).toBeNull();
    expect(actions.block?.blocker).toBe("not_registered");
  });

  it("refuses ids that are not UUIDs, so nothing odd reaches the command line", () => {
    const actions = terminalActions(terminal({ id: "t-1; rm -rf" }), {
      adminConfigured: true,
      tenantId: null,
    });
    expect(actions.every((a) => a.blocker === "invalid_id")).toBe(true);
  });

  it("uses the filter tenant only when it is a UUID", () => {
    const withFilter = byId(
      terminalActions(terminal({ tenantId: null }), { adminConfigured: true, tenantId: TENANT }),
    );
    expect(withFilter.show?.command).toContain(`--tenant ${TENANT}`);

    const junk = byId(
      terminalActions(terminal({ tenantId: null }), { adminConfigured: true, tenantId: "x y" }),
    );
    expect(junk.show?.command).toBe(`terminals show ${TERMINAL}`);
  });
});

describe("latestTelemetry", () => {
  it("returns the newest entry that carries telemetry for the terminal", () => {
    const entries = [
      logEntry({ fields: { terminal_id: "t-1", battery_pct: "80" } }),
      logEntry({ fields: { terminal_id: "t-1", battery_pct: "75", apk_version: "1.2.0" } }),
      logEntry({ fields: { terminal_id: "t-1" } }),
      logEntry({ fields: { terminal_id: "t-2", battery_pct: "10" } }),
    ];

    expect(latestTelemetry(entries, "t-1")).toEqual({
      battery: "75",
      temperature: null,
      freeRam: null,
      apkVersion: "1.2.0",
      camera: null,
    });
    expect(latestTelemetry(entries, "t-3")).toBeNull();
  });
});
