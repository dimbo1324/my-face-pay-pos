import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { makeEntry, must } from "@/test/fixtures";

const api = vi.hoisted(() => ({
  queryLogs: vi.fn(),
  getStatus: vi.fn(),
  getTraces: vi.fn(),
  getFiles: vi.fn(),
  getCapabilities: vi.fn(),
  getCliSchema: vi.fn(),
  getHealthServices: vi.fn(),
  getAlerts: vi.fn(),
  getFleetTerminals: vi.fn(),
  toggleIngestion: vi.fn(),
  simulate: vi.fn(),
  clearSimulated: vi.fn(),
}));

vi.mock("@/api/client", async (importOriginal) => {
  const original = await importOriginal<typeof import("@/api/client")>();
  return { ...original, consoleApi: api };
});

import { MAX_RING_ENTRIES, STREAM_URL, useConsoleStore } from "./useConsoleStore";

type Listener = (event: MessageEvent<string>) => void;

class MockEventSource {
  static instances: MockEventSource[] = [];
  readonly url: string;
  readyState = 0;
  onopen: (() => void) | null = null;
  onmessage: Listener | null = null;
  onerror: (() => void) | null = null;
  closed = false;
  private listeners = new Map<string, Listener[]>();

  constructor(url: string) {
    this.url = url;
    MockEventSource.instances.push(this);
  }

  addEventListener(kind: string, listener: Listener): void {
    this.listeners.set(kind, [...(this.listeners.get(kind) ?? []), listener]);
  }

  close(): void {
    this.closed = true;
    this.readyState = 2;
  }

  open(): void {
    this.readyState = 1;
    this.onopen?.();
  }

  fail(): void {
    this.onerror?.();
  }

  emit(kind: string, payload: unknown): void {
    const event = new MessageEvent<string>(kind, { data: JSON.stringify(payload) });
    if (kind === "message") {
      this.onmessage?.(event);
      return;
    }
    for (const listener of this.listeners.get(kind) ?? []) listener(event);
  }

  static latest(): MockEventSource {
    const instance = MockEventSource.instances[MockEventSource.instances.length - 1];
    if (!instance) throw new Error("no EventSource was created");
    return instance;
  }
}

const STATUS = {
  enabled: true,
  log_level: { local: "all", docker: "all", local_source: "default", docker_source: "default" },
  out_directory: "out",
  categories: [],
  services: [],
  active_traces_count: 0,
  error_count: 0,
  warn_count: 0,
  total_entries: 0,
  parsers: [],
};

function logsResponse(entries = [makeEntry(1)], enabled = true) {
  return {
    enabled,
    entries,
    total_matched: entries.length,
    latest_id: entries[entries.length - 1]?.id ?? 0,
    stats: {},
  };
}

const initialState = useConsoleStore.getState();

async function flush(): Promise<void> {
  await vi.advanceTimersByTimeAsync(0);
}

beforeEach(() => {
  vi.useFakeTimers();
  MockEventSource.instances = [];
  vi.stubGlobal("EventSource", MockEventSource);
  for (const fn of Object.values(api)) fn.mockReset();
  api.queryLogs.mockResolvedValue(logsResponse());
  api.getStatus.mockResolvedValue(STATUS);
  api.getTraces.mockResolvedValue({
    enabled: true,
    traces: [],
    topology: { nodes: [], links: [] },
  });
  api.getFiles.mockResolvedValue({ files: [] });
  for (const fn of [
    api.getCapabilities,
    api.getCliSchema,
    api.getHealthServices,
    api.getAlerts,
    api.getFleetTerminals,
  ]) {
    fn.mockRejectedValue(new Error("not needed"));
  }
  useConsoleStore.setState(initialState, true);
});

afterEach(() => {
  useConsoleStore.getState().stopRealtime();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe("realtime connection state", () => {
  it("polls until the stream opens, then reports live and stops polling", async () => {
    useConsoleStore.getState().startRealtime();
    await flush();

    expect(MockEventSource.latest().url).toBe(STREAM_URL);
    expect(useConsoleStore.getState().connectionState).toBe("polling");
    expect(useConsoleStore.getState().entries.map((e) => e.id)).toEqual([1]);

    MockEventSource.latest().open();
    await flush();
    expect(useConsoleStore.getState().connectionState).toBe("live");

    const callsAfterOpen = api.queryLogs.mock.calls.length;
    await vi.advanceTimersByTimeAsync(10_000);
    expect(api.queryLogs.mock.calls.length).toBe(callsAfterOpen);
  });

  it("falls back to polling on a stream error and reconnects to live", async () => {
    useConsoleStore.getState().startRealtime();
    await flush();
    const first = MockEventSource.latest();
    first.open();
    await flush();

    first.fail();
    expect(first.closed).toBe(true);
    expect(useConsoleStore.getState().connectionState).toBe("polling");

    const callsAfterError = api.queryLogs.mock.calls.length;
    await vi.advanceTimersByTimeAsync(2600);
    expect(api.queryLogs.mock.calls.length).toBeGreaterThan(callsAfterError);

    await vi.advanceTimersByTimeAsync(500);
    const second = MockEventSource.latest();
    expect(second).not.toBe(first);
    second.open();
    await flush();
    expect(useConsoleStore.getState().connectionState).toBe("live");
  });

  it("reports offline when the first poll fails and the stream never opened", async () => {
    api.queryLogs.mockRejectedValue(new Error("connection refused"));
    useConsoleStore.getState().startRealtime();
    await flush();
    expect(useConsoleStore.getState().connectionState).toBe("offline");
    expect(useConsoleStore.getState().lastError).toBe("connection refused");
  });

  it("stays live when a catch-up poll fails while the stream is open", async () => {
    useConsoleStore.getState().startRealtime();
    await flush();
    api.queryLogs.mockRejectedValue(new Error("blip"));
    MockEventSource.latest().open();
    await flush();
    expect(useConsoleStore.getState().connectionState).toBe("live");
  });

  it("reports paused when capture is disabled", async () => {
    api.queryLogs.mockResolvedValue(logsResponse([], false));
    api.getStatus.mockResolvedValue({ ...STATUS, enabled: false });
    useConsoleStore.getState().startRealtime();
    await flush();
    expect(useConsoleStore.getState().connectionState).toBe("paused");
  });

  it("ignores events from a stream that was replaced", async () => {
    useConsoleStore.getState().startRealtime();
    await flush();
    const stale = MockEventSource.latest();
    useConsoleStore.getState().stopRealtime();
    stale.open();
    stale.emit("entries", { kind: "entries", latest_id: 9, new_entries: [makeEntry(9)] });
    expect(useConsoleStore.getState().entries.some((e) => e.id === 9)).toBe(false);
  });
});

describe("stream events", () => {
  async function openStream(): Promise<MockEventSource> {
    useConsoleStore.getState().startRealtime();
    await flush();
    const es = MockEventSource.latest();
    es.open();
    await flush();
    return es;
  }

  it("ingests named 'entries' events and unnamed messages", async () => {
    const es = await openStream();
    es.emit("entries", { kind: "entries", latest_id: 2, new_entries: [makeEntry(2)] });
    es.emit("message", { kind: "entries", latest_id: 3, new_entries: [makeEntry(3)] });
    expect(useConsoleStore.getState().entries.map((e) => e.id)).toEqual([1, 2, 3]);
  });

  it("drops simulated entries on a 'cleared' event", async () => {
    const es = await openStream();
    es.emit("simulation", {
      kind: "simulation",
      latest_id: 5,
      new_entries: [makeEntry(5, { simulated: true })],
    });
    expect(useConsoleStore.getState().entries.map((e) => e.id)).toEqual([1, 5]);
    es.emit("cleared", { kind: "cleared", latest_id: 5, new_entries: [] });
    expect(useConsoleStore.getState().entries.map((e) => e.id)).toEqual([1]);
  });

  it("ignores malformed frames", async () => {
    const es = await openStream();
    const event = new MessageEvent<string>("message", { data: "not json" });
    es.onmessage?.(event);
    expect(useConsoleStore.getState().entries.map((e) => e.id)).toEqual([1]);
  });

  it("caps the buffer at the ring size", async () => {
    const es = await openStream();
    const batch = Array.from({ length: MAX_RING_ENTRIES + 10 }, (_, i) => makeEntry(i + 2));
    es.emit("entries", { kind: "entries", latest_id: batch.length + 1, new_entries: batch });
    const { entries } = useConsoleStore.getState();
    expect(entries).toHaveLength(MAX_RING_ENTRIES);
    expect(entries[entries.length - 1]?.id).toBe(MAX_RING_ENTRIES + 11);
  });

  it("counts buffered entries on a paused tab", async () => {
    const es = await openStream();
    const { activeTabId, toggleTabPause } = useConsoleStore.getState();
    toggleTabPause(activeTabId);
    es.emit("entries", {
      kind: "entries",
      latest_id: 3,
      new_entries: [makeEntry(2), makeEntry(3)],
    });
    const pausedTab = useConsoleStore.getState().tabs[0];
    expect(pausedTab?.bufferedCount).toBe(2);
    expect(pausedTab?.pausedSnapshot.map((e) => e.id)).toEqual([1]);

    toggleTabPause(activeTabId);
    const resumed = useConsoleStore.getState().tabs[0];
    expect(resumed?.paused).toBe(false);
    expect(resumed?.bufferedCount).toBe(0);
  });
});

describe("tabs and bookmarks", () => {
  it("adds, renames and closes tabs, activating the neighbour", () => {
    const store = useConsoleStore.getState();
    const second = store.addTab("Second");
    const third = useConsoleStore.getState().addTab("Third");
    expect(useConsoleStore.getState().activeTabId).toBe(third);

    expect(useConsoleStore.getState().renameTab(second, "  Errors  ")).toBe(true);
    expect(useConsoleStore.getState().renameTab(second, "   ")).toBe(false);
    expect(useConsoleStore.getState().tabs.find((t) => t.id === second)?.title).toBe("Errors");

    useConsoleStore.getState().setActiveTab(second);
    useConsoleStore.getState().closeTab(second);
    expect(useConsoleStore.getState().tabs.map((t) => t.id)).not.toContain(second);
    expect(useConsoleStore.getState().activeTabId).toBe(third);
  });

  it("never closes the last tab", () => {
    const { tabs, closeTab } = useConsoleStore.getState();
    closeTab(must(tabs[0]).id);
    expect(useConsoleStore.getState().tabs).toHaveLength(1);
  });

  it("creates a secondary tab for split view and clears it when that tab closes", () => {
    useConsoleStore.getState().setSplitMode(true);
    const state = useConsoleStore.getState();
    expect(state.splitMode).toBe(true);
    expect(state.tabs).toHaveLength(2);
    expect(state.secondaryTabId).not.toBe(state.activeTabId);

    useConsoleStore.getState().closeTab(must(state.secondaryTabId));
    expect(useConsoleStore.getState().secondaryTabId).toBeNull();
  });

  it("toggles bookmarks", () => {
    useConsoleStore.getState().toggleBookmark(7);
    expect(useConsoleStore.getState().bookmarks.has(7)).toBe(true);
    useConsoleStore.getState().toggleBookmark(7);
    expect(useConsoleStore.getState().bookmarks.has(7)).toBe(false);
  });
});
