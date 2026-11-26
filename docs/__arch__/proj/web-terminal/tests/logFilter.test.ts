import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { LogFilterEngine } from "../src/domain/logFilter.ts";
import type { LogEntry, TerminalTabState } from "../src/domain/types.ts";

function makeEntry(overrides: Partial<LogEntry> & { readonly id: number }): LogEntry {
  return {
    id: overrides.id,
    timestamp: overrides.timestamp ?? "2026-11-25T12:00:00.000Z",
    level: overrides.level ?? "INFO",
    category: overrides.category ?? "services",
    service: overrides.service ?? "gateway",
    node: overrides.node ?? "gateway",
    target: overrides.target ?? "gateway::api",
    message: overrides.message ?? "request processed",
    request_id: overrides.request_id ?? "req-100",
    span: overrides.span ?? "handle_sale",
    duration_ms: overrides.duration_ms ?? 18,
    decision: overrides.decision ?? null,
    outcome: overrides.outcome ?? null,
    file_path: overrides.file_path ?? "out/logs/gateway.jsonl",
    line_number: overrides.line_number ?? 1,
    format_id: overrides.format_id ?? "tracing-jsonl",
    simulated: overrides.simulated ?? false,
    fields: overrides.fields ?? {},
  };
}

function makeTab(overrides?: Partial<TerminalTabState>): TerminalTabState {
  return {
    id: overrides?.id ?? "tab-1",
    title: overrides?.title ?? "Stream #1",
    category: overrides?.category ?? "all",
    service: overrides?.service ?? "",
    level: overrides?.level ?? "ALL",
    search: overrides?.search ?? "",
    requestId: overrides?.requestId ?? "",
    file: overrides?.file ?? "",
    paused: overrides?.paused ?? false,
    autoScroll: overrides?.autoScroll ?? true,
    bookmarksOnly: overrides?.bookmarksOnly ?? false,
    bufferedCount: overrides?.bufferedCount ?? 0,
  };
}

describe("LogFilterEngine", () => {
  it("ranks severities monotonically and normalizes aliases", () => {
    assert.equal(LogFilterEngine.severityRank("TRACE"), 0);
    assert.equal(LogFilterEngine.severityRank("VERBOSE"), 0);
    assert.equal(LogFilterEngine.severityRank("DEBUG"), 1);
    assert.equal(LogFilterEngine.severityRank("INFO"), 2);
    assert.equal(LogFilterEngine.severityRank("WARN"), 3);
    assert.equal(LogFilterEngine.severityRank("WARNING"), 3);
    assert.equal(LogFilterEngine.severityRank("ERROR"), 4);
    assert.equal(LogFilterEngine.severityRank("FATAL"), 4);
    assert.equal(LogFilterEngine.severityRank("unknown-level"), 2);
  });

  it("maps severity levels to CSS modifiers", () => {
    assert.equal(LogFilterEngine.severityCssModifier("ERROR"), "error");
    assert.equal(LogFilterEngine.severityCssModifier("FATAL"), "error");
    assert.equal(LogFilterEngine.severityCssModifier("WARN"), "warn");
    assert.equal(LogFilterEngine.severityCssModifier("INFO"), "info");
    assert.equal(LogFilterEngine.severityCssModifier("DEBUG"), "debug");
    assert.equal(LogFilterEngine.severityCssModifier("TRACE"), "trace");
  });

  it("filters by category, service, and storage alias (qdrant/postgres)", () => {
    const entries: readonly LogEntry[] = [
      makeEntry({ id: 1, category: "android", service: "android-pos", node: "android-pos" }),
      makeEntry({ id: 2, category: "services", service: "identity-service", node: "qdrant" }),
      makeEntry({ id: 3, category: "docker", service: "postgres", node: "postgres" }),
      makeEntry({ id: 4, category: "services", service: "gateway", node: "gateway" }),
    ];
    const emptyBookmarks = new Set<number>();

    const androidOnly = LogFilterEngine.filter(
      entries,
      makeTab({ category: "android" }),
      emptyBookmarks,
    );
    assert.deepEqual(
      androidOnly.map((e) => e.id),
      [1],
    );

    const storageOnly = LogFilterEngine.filter(
      entries,
      makeTab({ service: "storage" }),
      emptyBookmarks,
    );
    assert.deepEqual(
      storageOnly.map((e) => e.id),
      [2, 3],
    );

    const gatewayOnly = LogFilterEngine.filter(
      entries,
      makeTab({ service: "gateway" }),
      emptyBookmarks,
    );
    assert.deepEqual(
      gatewayOnly.map((e) => e.id),
      [4],
    );
  });

  it("filters by minimum severity threshold", () => {
    const entries: readonly LogEntry[] = [
      makeEntry({ id: 1, level: "TRACE" }),
      makeEntry({ id: 2, level: "DEBUG" }),
      makeEntry({ id: 3, level: "INFO" }),
      makeEntry({ id: 4, level: "WARN" }),
      makeEntry({ id: 5, level: "ERROR" }),
    ];

    const warnAndUp = LogFilterEngine.filter(
      entries,
      makeTab({ level: "WARN" }),
      new Set<number>(),
    );
    assert.deepEqual(
      warnAndUp.map((e) => e.id),
      [4, 5],
    );

    const errorOnly = LogFilterEngine.filter(
      entries,
      makeTab({ level: "ERROR" }),
      new Set<number>(),
    );
    assert.deepEqual(
      errorOnly.map((e) => e.id),
      [5],
    );
  });

  it("filters by request_id, file path, and bookmarks", () => {
    const entries: readonly LogEntry[] = [
      makeEntry({
        id: 10,
        request_id: "req-pay-001",
        file_path: "out/logs/gateway.jsonl",
      }),
      makeEntry({
        id: 11,
        request_id: "req-pay-002",
        file_path: "out/logs/payment-adapter.jsonl",
      }),
      makeEntry({
        id: 12,
        request_id: null,
        file_path: "out/logs/gateway.jsonl",
      }),
    ];

    const byReq = LogFilterEngine.filter(
      entries,
      makeTab({ requestId: "pay-002" }),
      new Set<number>(),
    );
    assert.deepEqual(
      byReq.map((e) => e.id),
      [11],
    );

    const byFile = LogFilterEngine.filter(
      entries,
      makeTab({ file: "payment-adapter" }),
      new Set<number>(),
    );
    assert.deepEqual(
      byFile.map((e) => e.id),
      [11],
    );

    const byBookmarks = LogFilterEngine.filter(
      entries,
      makeTab({ bookmarksOnly: true }),
      new Set<number>([10, 12]),
    );
    assert.deepEqual(
      byBookmarks.map((e) => e.id),
      [10, 12],
    );
  });

  it("supports plain text search, /regex/ search, and graceful fallback on invalid regex", () => {
    const entries: readonly LogEntry[] = [
      makeEntry({
        id: 1,
        message: "MiniFASNet liveness score=0.98 passed",
        fields: { score: "0.98" },
      }),
      makeEntry({
        id: 2,
        message: "Spoof attempt rejected /[unclosed/ token",
        fields: { reason: "printed_photo" },
      }),
      makeEntry({
        id: 3,
        message: "Payment approved in 42ms",
        fields: { currency: "UYU" },
      }),
    ];
    const emptyBookmarks = new Set<number>();

    const plainText = LogFilterEngine.filter(
      entries,
      makeTab({ search: "uyu" }),
      emptyBookmarks,
    );
    assert.deepEqual(
      plainText.map((e) => e.id),
      [3],
    );

    const validRegex = LogFilterEngine.filter(
      entries,
      makeTab({ search: "/liveness\\s+score=0\\.9\\d/" }),
      emptyBookmarks,
    );
    assert.deepEqual(
      validRegex.map((e) => e.id),
      [1],
    );

    const invalidRegex = LogFilterEngine.filter(
      entries,
      makeTab({ search: "/[unclosed/" }),
      emptyBookmarks,
    );
    assert.deepEqual(
      invalidRegex.map((e) => e.id),
      [2],
    );
  });
});
