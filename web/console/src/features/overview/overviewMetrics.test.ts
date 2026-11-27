import { describe, expect, it } from "vitest";
import { health, logEntry, probe, serviceRow, statusResponse, trace } from "./fixtures";
import {
  computeOverviewMetrics,
  fillTemplate,
  formatMs,
  formatPercent,
  NO_DATA,
  percentile,
  ratio,
  traceSeries,
} from "./overviewMetrics";

const EMPTY = { status: null, healthServices: null, traces: [], entries: [] };

describe("ratio", () => {
  it("returns no percentage for a zero denominator", () => {
    expect(ratio(0, 0).pct).toBeNull();
    expect(formatPercent(ratio(0, 0).pct)).toBe(NO_DATA);
  });

  it("computes the percentage for valid input", () => {
    expect(ratio(9, 10).pct).toBeCloseTo(90);
    expect(ratio(0, 4).pct).toBe(0);
  });

  it("rejects impossible or non-finite input instead of clamping", () => {
    expect(ratio(5, 4).pct).toBeNull();
    expect(ratio(-1, 4).pct).toBeNull();
    expect(ratio(Number.NaN, 4).pct).toBeNull();
    expect(ratio(1, Number.POSITIVE_INFINITY).pct).toBeNull();
  });
});

describe("formatting", () => {
  it("formats percentages and missing values", () => {
    expect(formatPercent(null)).toBe(NO_DATA);
    expect(formatPercent(undefined)).toBe(NO_DATA);
    expect(formatPercent(Number.NaN)).toBe(NO_DATA);
    expect(formatPercent(66.6)).toBe("67%");
    expect(formatPercent(0)).toBe("0%");
  });

  it("formats durations", () => {
    expect(formatMs(null)).toBe(NO_DATA);
    expect(formatMs(-3)).toBe(NO_DATA);
    expect(formatMs(5.4)).toBe("5 ms");
    expect(formatMs(5523)).toBe("5523 ms");
    expect(formatMs(12_345)).toBe("12.3 s");
  });

  it("fills templates and leaves unknown keys intact", () => {
    expect(fillTemplate("slower than {ms} ms", { ms: 1000 })).toBe("slower than 1000 ms");
    expect(fillTemplate("{a} {b}", { a: 1 })).toBe("1 {b}");
  });
});

describe("percentile", () => {
  it("uses the nearest-rank method and ignores invalid samples", () => {
    expect(percentile([], 90)).toBeNull();
    expect(percentile([5], 90)).toBe(5);
    expect(percentile([1, 2, 3, 4, 5, 6, 7, 8, 9, 10], 90)).toBe(9);
    expect(percentile([Number.NaN, -1, 40, 20], 50)).toBe(20);
  });
});

describe("computeOverviewMetrics", () => {
  it("reports no data instead of 100 % when nothing is known", () => {
    const m = computeOverviewMetrics(EMPTY);

    expect(m.probed).toBe(false);
    expect(m.services.pct).toBeNull();
    expect(m.payments.pct).toBeNull();
    expect(m.matchPct).toBeNull();
    expect(m.p90LatencyMs).toBeNull();
    expect(m.paymentsSource).toBeNull();
  });

  it("does not borrow the services ratio as a match rate", () => {
    const m = computeOverviewMetrics({
      ...EMPTY,
      healthServices: health([serviceRow("gateway"), serviceRow("identity-service")]),
    });

    expect(m.services.pct).toBe(100);
    expect(m.matchPct).toBeNull();
  });

  it("counts only healthy services, not merely live ones", () => {
    const m = computeOverviewMetrics({
      ...EMPTY,
      healthServices: health([
        serviceRow("gateway"),
        serviceRow("slow", { latencyMs: 5523 }),
        serviceRow("dead", { live: probe(false, "timeout"), ready: probe(false, "timeout") }),
      ]),
    });

    expect(m.services.numerator).toBe(1);
    expect(m.services.denominator).toBe(3);
    expect(m.servicesDegraded).toBe(1);
  });

  it("prefers service metrics for payments and match rate", () => {
    const m = computeOverviewMetrics({
      ...EMPTY,
      healthServices: health([serviceRow("gateway")], {
        paymentsTotal: 10,
        paymentsApproved: 9,
        paymentsStuck: 1,
        identificationsTotal: 20,
        matchRatePct: 75,
        gatewayP90Ms: 180,
      }),
      traces: [trace("a", { outcome: "declined" })],
    });

    expect(m.payments.pct).toBeCloseTo(90);
    expect(m.paymentsStuck).toBe(1);
    expect(m.paymentsSource).toBe("metrics");
    expect(m.matchPct).toBe(75);
    expect(m.match.numerator).toBe(15);
    expect(m.p90LatencyMs).toBe(180);
    expect(m.p90Source).toBe("gateway");
  });

  it("falls back to settled payment traces and excludes in-flight ones", () => {
    const m = computeOverviewMetrics({
      ...EMPTY,
      traces: [
        trace("a", { outcome: "approved" }),
        trace("b", { outcome: "declined" }),
        trace("c", { status: "in_progress", outcome: null }),
        trace("d", { flow_kind: "identification", outcome: "matched" }),
      ],
    });

    expect(m.payments.numerator).toBe(1);
    expect(m.payments.denominator).toBe(2);
    expect(m.paymentsStuck).toBe(1);
    expect(m.paymentsSource).toBe("traces");
  });

  it("yields no approval rate when only in-flight payments exist", () => {
    const m = computeOverviewMetrics({
      ...EMPTY,
      traces: [trace("a", { status: "pending", outcome: null })],
    });

    expect(m.payments.pct).toBeNull();
    expect(m.paymentsStuck).toBe(1);
  });

  it("derives the match rate from logged decisions only", () => {
    const m = computeOverviewMetrics({
      ...EMPTY,
      entries: [
        logEntry({ decision: "matched" }),
        logEntry({ decision: "not_found" }),
        logEntry({ outcome: "approved" }),
      ],
    });

    expect(m.match.denominator).toBe(2);
    expect(m.matchPct).toBe(50);
    expect(m.matchSource).toBe("logs");
  });

  it("takes error and warning counts from the status endpoint when present", () => {
    const m = computeOverviewMetrics({
      ...EMPTY,
      status: statusResponse({ error_count: 11, warn_count: 63 }),
      entries: [logEntry({ level: "ERROR" })],
    });

    expect(m.errorCount).toBe(11);
    expect(m.warnCount).toBe(63);
  });

  it("counts liveness refusals from decisions, not free text", () => {
    const m = computeOverviewMetrics({
      ...EMPTY,
      entries: [
        logEntry({ decision: "spoof_detected" }),
        logEntry({ message: "refused to start because port in use" }),
      ],
    });

    expect(m.livenessRefusals).toBe(1);
  });
});

describe("traceSeries", () => {
  it("returns an empty series when fewer than two traces exist", () => {
    expect(traceSeries([])).toEqual({ labels: [], latency: [] });
    expect(traceSeries([trace("a")]).latency).toEqual([]);
  });

  it("orders real samples by time and keeps the latest ones", () => {
    const series = traceSeries(
      [
        trace("b", { updated_at: "2026-11-26T21:00:02Z", total_duration_ms: 20 }),
        trace("a", { updated_at: "2026-11-26T21:00:01Z", total_duration_ms: 10 }),
        trace("c", { updated_at: "2026-11-26T21:00:03Z", total_duration_ms: 30 }),
      ],
      2,
    );

    expect(series.latency).toEqual([20, 30]);
    expect(series.labels).toEqual(["21:00:02", "21:00:03"]);
  });
});
