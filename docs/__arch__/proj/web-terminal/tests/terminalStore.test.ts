import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { escapeAttr, escapeHtml, formatBytes } from "../src/core/Dom.ts";
import { EventBus } from "../src/core/EventBus.ts";
import { SafeStorage } from "../src/core/SafeStorage.ts";
import { LOG_CATEGORIES } from "../src/domain/types.ts";
import { resolveActiveLevelForScope } from "../src/features/settings/SettingsView.ts";
import { formatHighlightedJson } from "../src/features/terminal/LogInspectorDrawer.ts";
import { classifyStatusTone, spriteIcon, traceStatusBadgeClass } from "../src/features/ui/icons.ts";
import { ApiClient } from "../src/services/ApiClient.ts";
import { StreamService } from "../src/services/StreamService.ts";
import { TerminalStore } from "../src/services/TerminalStore.ts";
import { ThemeService } from "../src/services/ThemeService.ts";
import type { LogEntry, StatusResponse } from "../src/domain/types.ts";

function makeEntry(overrides: Partial<LogEntry> & { readonly id: number }): LogEntry {
  return {
    id: overrides.id,
    timestamp: overrides.timestamp ?? "2026-11-25T12:00:00.000Z",
    level: overrides.level ?? "INFO",
    category: overrides.category ?? "services",
    service: overrides.service ?? "gateway",
    node: overrides.node ?? "gateway",
    target: overrides.target ?? "gateway::http",
    message: overrides.message ?? "ok",
    request_id: overrides.request_id ?? "req-1",
    span: overrides.span ?? null,
    duration_ms: overrides.duration_ms ?? 12,
    decision: overrides.decision ?? null,
    outcome: overrides.outcome ?? null,
    file_path: overrides.file_path ?? "out/logs/gateway.jsonl",
    line_number: overrides.line_number ?? 1,
    format_id: overrides.format_id ?? "tracing-jsonl",
    simulated: overrides.simulated ?? false,
    fields: overrides.fields ?? {},
  };
}

describe("Core utilities & Services", () => {
  it("escapes HTML/attributes and formats bytes and SVG icons safely", () => {
    assert.equal(escapeHtml(`<script>"a"&'b'</script>`), "&lt;script&gt;&quot;a&quot;&amp;&#39;b&#39;&lt;/script&gt;");
    assert.equal(escapeAttr("`\"'"), "&#96;&quot;&#39;");
    assert.equal(formatBytes(0), "0 B");
    assert.equal(formatBytes(512), "512 B");
    assert.equal(formatBytes(2048), "2.0 KB");
    assert.equal(
      spriteIcon("i-terminal", "icon--sm"),
      `<svg class="icon icon--sm" aria-hidden="true" focusable="false"><use href="#i-terminal"></use></svg>`,
    );
    assert.ok(LOG_CATEGORIES.includes("admin"));
  });

  it("delivers typed events on EventBus and unsubscribes cleanly", () => {
    const bus = new EventBus<{ readonly toast: { readonly text: string } }>();
    const received: string[] = [];

    const off = bus.on("toast", (payload) => {
      received.push(payload.text);
    });

    bus.emit("toast", { text: "first" });
    off();
    bus.emit("toast", { text: "second" });

    assert.deepEqual(received, ["first"]);
  });

  it("persists ThemeService mode in SafeStorage", () => {
    const storage = new SafeStorage(null);
    const theme = new ThemeService(storage);

    assert.equal(theme.theme, "dark");
    assert.equal(theme.toggle(), "light");
    assert.equal(storage.read("facepay-log-terminal-theme"), "light");

    const restored = new ThemeService(storage);
    assert.equal(restored.theme, "light");
  });

  it("manages TerminalStore ingestion, tabs, split view, bookmarks, and simulation cleanup", () => {
    const store = new TerminalStore();

    store.ingestEntries(
      [
        makeEntry({ id: 1, node: "gateway", level: "INFO", simulated: false }),
        makeEntry({ id: 2, node: "qdrant", level: "WARN", simulated: true, duration_ms: 9 }),
        makeEntry({ id: 3, node: "payment-adapter", level: "ERROR", simulated: true }),
      ],
      true,
    );

    assert.equal(store.get("latestId"), 3);
    assert.equal(store.get("errorCount"), 1);
    assert.equal(store.get("warnCount"), 1);
    assert.equal(store.get("nodeMetrics").storage.count, 1);
    assert.equal(store.get("nodeMetrics").storage.status, "warn");
    assert.equal(store.get("nodeMetrics")["payment-adapter"].status, "error");

    store.toggleSplitView();
    assert.equal(store.get("splitView"), true);
    assert.equal(store.get("tabs").length, 2);
    assert.ok(store.get("secondaryTabId") !== null);

    const primaryId = store.get("activeTabId");
    store.updateTab(primaryId, { paused: true });
    store.ingestEntries([makeEntry({ id: 4, node: "audit-service", level: "INFO" })], false);
    assert.equal(store.getTab(primaryId)?.bufferedCount, 1);

    store.updateTab(primaryId, { paused: false });
    assert.equal(store.getTab(primaryId)?.bufferedCount, 0);

    assert.equal(store.toggleBookmark(2), true);
    assert.equal(store.get("bookmarks").has(2), true);
    assert.equal(store.toggleBookmark(2), false);

    store.clearSimulatedEntries();
    assert.deepEqual(
      store.get("entries").map((entry) => entry.id),
      [1, 4],
    );
    assert.equal(store.get("errorCount"), 0);
  });

  it("builds export URLs matching active tab filters", () => {
    const api = new ApiClient("http://127.0.0.1:8086");
    const store = new TerminalStore();
    const tab = store.getActiveTab();
    store.updateTab(tab.id, {
      category: "services",
      service: "gateway",
      level: "WARN",
      requestId: "req-42",
      search: "timeout",
    });

    const url = api.buildExportUrl("csv", store.getActiveTab());
    assert.equal(
      url,
      "http://127.0.0.1:8086/api/v1/export?format=csv&category=services&service=gateway&level=WARN&request_id=req-42&search=timeout",
    );
  });

  it("defaults logLevel to all and trusts server error/warn counts in setStatus", () => {
    const store = new TerminalStore();
    assert.equal(store.get("logLevel").local, "all");
    assert.equal(store.get("logLevel").docker, "all");

    store.ingestEntries(
      [
        makeEntry({ id: 1, level: "ERROR" }),
        makeEntry({ id: 2, level: "WARN" }),
      ],
      true,
    );
    assert.equal(store.get("errorCount"), 1);
    assert.equal(store.get("warnCount"), 1);

    const clearedStatus: StatusResponse = {
      enabled: true,
      log_level: {
        local: "important",
        docker: "all",
        local_source: "file",
        docker_source: "default",
      },
      out_directory: "out",
      categories: [],
      services: [],
      active_traces_count: 0,
      error_count: 0,
      warn_count: 0,
      total_entries: 0,
      parsers: [],
    };
    store.setStatus(clearedStatus);
    assert.equal(store.get("errorCount"), 0);
    assert.equal(store.get("warnCount"), 0);
  });

  it("highlights JSON strings containing &, <, >, and single quotes cleanly", () => {
    const entry = makeEntry({
      id: 99,
      message: `a & b <tag> 'single' "double"`,
      fields: { query: "x=1&y=2" },
    });

    const html = formatHighlightedJson(entry);
    assert.ok(
      html.includes(
        `<span class="json-str">&quot;a &amp; b &lt;tag&gt; &#39;single&#39; \\&quot;double\\&quot;&quot;</span>`,
      ),
    );
    assert.ok(html.includes(`<span class="json-key">&quot;query&quot;:</span>`));
    assert.ok(html.includes(`<span class="json-str">&quot;x=1&amp;y=2&quot;</span>`));
    assert.ok(!html.includes("<tag>"));
  });

  it("resolves SettingsView active level for both/local/docker scopes accurately", () => {
    const same = {
      local: "important",
      docker: "important",
      local_source: "file",
      docker_source: "file",
    };
    const split = {
      local: "all",
      docker: "off",
      local_source: "file",
      docker_source: "file",
    };

    assert.equal(resolveActiveLevelForScope(same, "both"), "important");
    assert.equal(resolveActiveLevelForScope(split, "both"), null);
    assert.equal(resolveActiveLevelForScope(split, "local"), "all");
    assert.equal(resolveActiveLevelForScope(split, "docker"), "off");
  });

  it("skips pollIncremental while SSE is connected", async () => {
    let fetchCalls = 0;
    const api = new ApiClient("", async () => {
      fetchCalls += 1;
      return new Response(
        JSON.stringify({
          enabled: true,
          log_level: {
            local: "all",
            docker: "all",
            local_source: "default",
            docker_source: "default",
          },
          out_directory: "out",
          categories: [],
          services: [],
          active_traces_count: 0,
          error_count: 0,
          warn_count: 0,
          total_entries: 0,
          parsers: [],
          entries: [],
          total_matched: 0,
          latest_id: 0,
          stats: { error_count: 0, warn_count: 0, info_count: 0, debug_count: 0 },
          traces: [],
          topology: { nodes: [], links: [] },
          files: [],
        }),
        { status: 200, headers: { "Content-Type": "application/json" } },
      );
    });

    const originalEventSource = globalThis.EventSource;
    const createdSources: FakeEventSource[] = [];
    class FakeEventSource {
      public onopen: (() => void) | null = null;
      public onerror: (() => void) | null = null;
      public onmessage: ((event: MessageEvent<string>) => void) | null = null;
      public constructor(_url: string) {
        createdSources.push(this);
      }
      public addEventListener(_type: string, _listener: EventListener): void {}
      public close(): void {}
    }

    (globalThis as unknown as { EventSource: typeof FakeEventSource }).EventSource = FakeEventSource;
    const store = new TerminalStore();
    const stream = new StreamService(api, store, { pollIntervalMs: 60_000 });
    try {
      stream.start();
      await Promise.resolve();
      await Promise.resolve();
      const afterStartCalls = fetchCalls;
      assert.ok(afterStartCalls > 0);
      assert.equal(createdSources.length, 1);

      createdSources[0]?.onopen?.();
      await stream.pollIncremental();
      assert.equal(fetchCalls, afterStartCalls);
    } finally {
      stream.stop();
      (globalThis as unknown as { EventSource: typeof EventSource }).EventSource =
        originalEventSource;
    }
  });

  it("classifies status tones consistently across badges and renderers", () => {
    assert.equal(classifyStatusTone("spoof_blocked", null), "error");
    assert.equal(classifyStatusTone("ambiguous", null), "warn");
    assert.equal(classifyStatusTone("approved", null), "ok");
    assert.equal(classifyStatusTone("running", null), "info");
    assert.equal(traceStatusBadgeClass("ok", "approved"), "badge badge--ok");
    assert.equal(traceStatusBadgeClass("error", "bank_decline"), "badge badge--error");
  });
});
