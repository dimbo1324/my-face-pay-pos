import { describe, expect, it } from "vitest";
import type { PrometheusAlert } from "@/api/types";
import {
  activeAlerts,
  cleanMessage,
  formatClock,
  MAX_ALERT_MESSAGE,
  selectRecentAlerts,
  toAlertRow,
  toPrometheusAlertRow,
} from "./alertRows";
import { logEntry } from "./fixtures";

describe("cleanMessage", () => {
  it.each([
    ['"error": null'],
    ['"error": null,'],
    ["error: null"],
    ['"warnings": []'],
    ['"detail": ""'],
    ['"failed": false'],
    ["},"],
    ["null"],
    ["   "],
  ])("drops the non-message %j", (raw) => {
    expect(cleanMessage(raw)).toBeNull();
  });

  it("keeps real messages and collapses whitespace", () => {
    expect(cleanMessage("  payment   adapter\n timed out ")).toBe("payment adapter timed out");
    expect(cleanMessage('"error": "connection refused"')).toBe('"error": "connection refused"');
  });

  it("truncates long messages", () => {
    const text = cleanMessage("x".repeat(500));
    expect(text).toHaveLength(MAX_ALERT_MESSAGE);
    expect(text?.endsWith("…")).toBe(true);
  });

  it("rejects non-string input", () => {
    expect(cleanMessage(undefined)).toBeNull();
    expect(cleanMessage(null)).toBeNull();
    expect(cleanMessage({})).toBeNull();
  });
});

describe("toAlertRow", () => {
  it("formats an error entry without null fields", () => {
    const row = toAlertRow(
      logEntry({ id: 7, level: "error", service: "gateway", message: "nonce replay rejected" }),
    );

    expect(row).toEqual({
      id: 7,
      level: "ERROR",
      service: "gateway",
      time: "21:00:00 UTC",
      message: "nonce replay rejected",
      requestId: null,
    });
  });

  it("maps WARNING to WARN and skips INFO", () => {
    expect(toAlertRow(logEntry({ level: "WARNING", message: "slow" }))?.level).toBe("WARN");
    expect(toAlertRow(logEntry({ level: "INFO", message: "fine" }))).toBeNull();
  });

  it("falls back to the category when the service is blank", () => {
    const row = toAlertRow(logEntry({ level: "WARN", service: " ", category: "reports" }));
    expect(row?.service).toBe("reports");
  });

  it("omits an unparseable timestamp instead of showing garbage", () => {
    expect(toAlertRow(logEntry({ level: "WARN", timestamp: "not a date" }))?.time).toBeNull();
    expect(formatClock(null)).toBeNull();
  });
});

describe("selectRecentAlerts", () => {
  it("returns the newest meaningful warnings first and drops JSON noise", () => {
    const rows = selectRecentAlerts(
      [
        logEntry({ id: 1, level: "WARN", message: "first" }),
        logEntry({ id: 2, level: "ERROR", category: "reports", message: '"error": null' }),
        logEntry({ id: 3, level: "INFO", message: "info" }),
        logEntry({ id: 4, level: "ERROR", message: "second" }),
      ],
      5,
    );

    expect(rows.map((r) => r.id)).toEqual([4, 1]);
  });

  it("respects the limit", () => {
    const entries = Array.from({ length: 10 }, (_, i) =>
      logEntry({ id: 100 + i, level: "WARN", message: `w${i}` }),
    );
    expect(selectRecentAlerts(entries, 3).map((r) => r.id)).toEqual([109, 108, 107]);
  });
});

function alert(overrides: Partial<PrometheusAlert>): PrometheusAlert {
  return {
    labels: { alertname: "GatewayDown", severity: "critical" },
    annotations: { summary: "Gateway is down" },
    state: "firing",
    activeAt: "2026-11-26T20:00:00Z",
    value: "1",
    ...overrides,
  };
}

describe("Prometheus alerts", () => {
  it("reads name, severity and summary from labels and annotations", () => {
    expect(toPrometheusAlertRow(alert({}), 0)).toEqual({
      key: "GatewayDown-2026-11-26T20:00:00Z",
      name: "GatewayDown",
      severity: "critical",
      state: "firing",
      summary: "Gateway is down",
      activeAt: "2026-11-26T20:00:00Z",
    });
  });

  it("tolerates missing labels and annotations", () => {
    const row = toPrometheusAlertRow(
      alert({ labels: null, annotations: null, state: "", activeAt: null }),
      2,
    );

    expect(row.name).toBe("alert-3");
    expect(row.severity).toBeNull();
    expect(row.summary).toBeNull();
    expect(row.state).toBe("unknown");
  });

  it("lists firing alerts before pending ones and drops inactive", () => {
    const rows = activeAlerts([
      alert({ labels: { alertname: "B" }, state: "pending" }),
      alert({ labels: { alertname: "Z" }, state: "firing" }),
      alert({ labels: { alertname: "A" }, state: "inactive" }),
    ]);

    expect(rows.map((r) => r.name)).toEqual(["Z", "B"]);
    expect(activeAlerts(undefined)).toEqual([]);
  });
});
