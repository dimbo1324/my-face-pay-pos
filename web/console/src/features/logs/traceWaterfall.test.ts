import { describe, expect, it } from "vitest";
import { makeHop, makeTrace } from "@/test/fixtures";
import {
  computeWaterfall,
  filterTraces,
  MIN_BAR_WIDTH_PCT,
  traceStatusColor,
  UNKNOWN_HOP_DURATION_MS,
} from "./traceWaterfall";

describe("computeWaterfall", () => {
  it("places hops by their start timestamps relative to the trace start", () => {
    const trace = makeTrace({
      started_at: "2026-11-26T12:00:00.000Z",
      total_duration_ms: 100,
      hops: [
        makeHop({ started_at: "2026-11-26T12:00:00.000Z", duration_ms: 20 }),
        makeHop({ started_at: "2026-11-26T12:00:00.050Z", duration_ms: 50 }),
      ],
    });
    const waterfall = computeWaterfall(trace);
    expect(waterfall.timeBase).toBe("timestamps");
    expect(waterfall.spanMs).toBe(100);
    expect(waterfall.rows.map((r) => [r.offsetMs, r.leftPct, r.widthPct])).toEqual([
      [0, 0, 20],
      [50, 50, 50],
    ]);
  });

  it("falls back to sequential offsets when all hops share one timestamp", () => {
    const trace = makeTrace({
      hops: [makeHop({ duration_ms: 30 }), makeHop({ duration_ms: 10 })],
    });
    const waterfall = computeWaterfall(trace);
    expect(waterfall.timeBase).toBe("sequential");
    expect(waterfall.spanMs).toBe(40);
    expect(waterfall.rows.map((r) => r.offsetMs)).toEqual([0, 30]);
    expect(waterfall.rows[1]?.leftPct).toBe(75);
  });

  it("falls back to sequential offsets on unparsable timestamps", () => {
    const trace = makeTrace({
      hops: [makeHop({ started_at: "nonsense" }), makeHop({ started_at: "2026-11-26T12:00:01Z" })],
    });
    expect(computeWaterfall(trace).timeBase).toBe("sequential");
  });

  it("marks unknown durations and gives them a visible placeholder width", () => {
    const trace = makeTrace({ hops: [makeHop({ duration_ms: null })] });
    const [row] = computeWaterfall(trace).rows;
    expect(row?.measured).toBe(false);
    expect(row?.durationMs).toBe(UNKNOWN_HOP_DURATION_MS);
  });

  it("keeps every bar inside the track and at least the minimum width", () => {
    const trace = makeTrace({
      started_at: "2026-11-26T12:00:00.000Z",
      total_duration_ms: 1000,
      hops: [
        makeHop({ started_at: "2026-11-26T12:00:00.999Z", duration_ms: 0 }),
        makeHop({ started_at: "2026-11-26T11:59:59.000Z", duration_ms: 1 }),
      ],
    });
    for (const row of computeWaterfall(trace).rows) {
      expect(row.widthPct).toBeGreaterThanOrEqual(MIN_BAR_WIDTH_PCT);
      expect(row.leftPct).toBeGreaterThanOrEqual(0);
      expect(row.leftPct + row.widthPct).toBeLessThanOrEqual(100);
    }
  });

  it("handles a trace without hops", () => {
    const waterfall = computeWaterfall(makeTrace());
    expect(waterfall.rows).toEqual([]);
    expect(waterfall.spanMs).toBe(1);
  });
});

describe("filterTraces", () => {
  const traces = [
    makeTrace({ request_id: "req-old", flow_kind: "enrollment" }),
    makeTrace({
      request_id: "req-new",
      outcome: "declined",
      hops: [makeHop({ service: "payment-adapter" })],
    }),
  ];

  it("lists newest first", () => {
    expect(filterTraces(traces, "").map((t) => t.request_id)).toEqual(["req-new", "req-old"]);
  });

  it("matches id, flow, outcome and hop service", () => {
    expect(filterTraces(traces, "ENROLL").map((t) => t.request_id)).toEqual(["req-old"]);
    expect(filterTraces(traces, "declined").map((t) => t.request_id)).toEqual(["req-new"]);
    expect(filterTraces(traces, "payment-adapter").map((t) => t.request_id)).toEqual(["req-new"]);
    expect(filterTraces(traces, "nothing")).toEqual([]);
  });
});

describe("traceStatusColor", () => {
  it("maps outcomes to status tokens", () => {
    expect(traceStatusColor("Approved")).toBe("var(--status-success)");
    expect(traceStatusColor("declined")).toBe("var(--status-warning)");
    expect(traceStatusColor("spoof")).toBe("var(--status-danger)");
    expect(traceStatusColor("active")).toBe("var(--status-info)");
  });
});
