import { describe, expect, it } from "vitest";
import type { HealthProbeOutcome } from "@/api/types";
import { probe, serviceRow } from "./fixtures";
import { classifyService, SLOW_PROBE_MS, sortServicesBySeverity } from "./serviceHealth";

describe("classifyService", () => {
  it("is healthy when both probes pass quickly", () => {
    const result = classifyService(serviceRow("gateway"));

    expect(result.state).toBe("healthy");
    expect(result.live).toBe("ok");
    expect(result.ready).toBe("ok");
    expect(result.reasons).toEqual([]);
  });

  it("is down when the liveness probe timed out, whatever the latency", () => {
    const result = classifyService(
      serviceRow("identity-service", {
        healthy: false,
        live: probe(false, "timeout: global"),
        ready: probe(false, "timeout: global"),
        latencyMs: 5523,
        metricsReachable: false,
        metricsCount: 0,
      }),
    );

    expect(result.state).toBe("down");
    expect(result.ready).toBe("failed");
    expect(result.readyDetail).toBe("timeout: global");
    expect(result.reasons).toEqual([]);
  });

  it("is degraded when live but not ready", () => {
    const result = classifyService(serviceRow("audit-service", { ready: probe(false, "db") }));

    expect(result.state).toBe("degraded");
    expect(result.reasons).toContain("not_ready");
  });

  it("is degraded when probes pass but are slower than the threshold", () => {
    const result = classifyService(serviceRow("worker", { latencyMs: SLOW_PROBE_MS + 1 }));

    expect(result.state).toBe("degraded");
    expect(result.reasons).toEqual(["slow"]);
  });

  it("notes a missing metrics endpoint without degrading the service", () => {
    const result = classifyService(
      serviceRow("log-terminal", { metricsReachable: false, metricsCount: 0 }),
    );

    expect(result.state).toBe("healthy");
    expect(result.reasons).toEqual(["metrics_unreachable"]);
  });

  it("fails closed on a non-2xx status even when ok is set", () => {
    const odd: HealthProbeOutcome = { ...probe(true), statusCode: 503 };
    expect(classifyService(serviceRow("gateway", { live: odd })).state).toBe("down");
  });

  it("fails closed on a legacy boolean or missing probe payload", () => {
    const legacy = serviceRow("gateway", {
      live: true as unknown as HealthProbeOutcome,
      ready: undefined as unknown as HealthProbeOutcome,
    });
    const result = classifyService(legacy);

    expect(result.state).toBe("down");
    expect(result.liveDetail).toBeNull();
  });

  it("treats a negative or non-finite latency as unknown", () => {
    expect(classifyService(serviceRow("a", { latencyMs: Number.NaN })).latencyMs).toBeNull();
    expect(classifyService(serviceRow("a", { latencyMs: -1 })).latencyMs).toBeNull();
  });
});

describe("sortServicesBySeverity", () => {
  it("lists down services first, then degraded, then healthy, by name", () => {
    const sorted = sortServicesBySeverity([
      serviceRow("b-ok"),
      serviceRow("slow", { latencyMs: 4000 }),
      serviceRow("a-ok"),
      serviceRow("dead", { live: probe(false) }),
    ]);

    expect(sorted.map((s) => s.entry.name)).toEqual(["dead", "slow", "a-ok", "b-ok"]);
  });
});
