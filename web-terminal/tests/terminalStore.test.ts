import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { escapeAttr, escapeHtml, formatBytes, iconSvg } from "../src/core/Dom.ts";
import { EventBus } from "../src/core/EventBus.ts";
import { SafeStorage } from "../src/core/SafeStorage.ts";
import { ApiClient } from "../src/services/ApiClient.ts";
import { TerminalStore } from "../src/services/TerminalStore.ts";
import { ThemeService } from "../src/services/ThemeService.ts";
import type { LogEntry } from "../src/domain/types.ts";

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
      iconSvg("terminal", "icon--sm"),
      `<svg class="icon icon--sm" aria-hidden="true" focusable="false"><use href="#icon-terminal"></use></svg>`,
    );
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
});
