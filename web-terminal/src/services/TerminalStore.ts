import { Store } from "../core/Store.ts";
import { LogFilterEngine } from "../domain/logFilter.ts";
import { PIPELINE_NODES, resolvePipelineNode } from "../domain/pipelineModel.ts";
import type {
  CategoryCountView,
  ConnectionState,
  DiscoveredFile,
  LogEntry,
  LogLevelView,
  NodeHealthStatus,
  NodeRuntimeMetrics,
  ParserDescriptor,
  PipelineNodeId,
  ProcessTrace,
  ServiceCountView,
  StatusResponse,
  TerminalTabState,
  TopologyGraph,
  ViewId,
} from "../domain/types.ts";

const MAX_STORED_ENTRIES = 6000;

export interface TerminalState extends Record<string, unknown> {
  readonly activeView: ViewId;
  readonly connection: ConnectionState;
  readonly runtimeEnabled: boolean;
  readonly logLevel: LogLevelView;
  readonly outDirectory: string;
  readonly entries: readonly LogEntry[];
  readonly traces: readonly ProcessTrace[];
  readonly topology: TopologyGraph;
  readonly files: readonly DiscoveredFile[];
  readonly parsers: readonly ParserDescriptor[];
  readonly categories: readonly CategoryCountView[];
  readonly services: readonly ServiceCountView[];
  readonly tabs: readonly TerminalTabState[];
  readonly activeTabId: string;
  readonly secondaryTabId: string | null;
  readonly splitView: boolean;
  readonly bookmarks: ReadonlySet<number>;
  readonly selectedTraceId: string | null;
  readonly selectedLogId: number | null;
  readonly drawerOpen: boolean;
  readonly nodeMetrics: Readonly<Record<PipelineNodeId, NodeRuntimeMetrics>>;
  readonly errorCount: number;
  readonly warnCount: number;
  readonly latestId: number;
}

const DEFAULT_LOG_LEVEL: LogLevelView = {
  local: "important",
  docker: "important",
  local_source: "default",
  docker_source: "default",
};

const EMPTY_TOPOLOGY: TopologyGraph = {
  nodes: [],
  links: [],
};

function createIdleMetricsMap(): Record<PipelineNodeId, NodeRuntimeMetrics> {
  const map = {} as Record<PipelineNodeId, NodeRuntimeMetrics>;
  for (const spec of PIPELINE_NODES) {
    map[spec.id] = {
      count: 0,
      errorCount: 0,
      warnCount: 0,
      lastLatencyMs: null,
      status: "idle",
      lastSeenAt: null,
    };
  }
  return map;
}

function createTab(
  id: string,
  title: string,
  overrides?: Partial<Omit<TerminalTabState, "id">>,
): TerminalTabState {
  return {
    id,
    title: overrides?.title ?? title,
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

function computeStatus(count: number, warnCount: number, errorCount: number): NodeHealthStatus {
  if (errorCount > 0) {
    return "error";
  }
  if (warnCount > 0) {
    return "warn";
  }
  if (count > 0) {
    return "ok";
  }
  return "idle";
}

function pickNewerTimestamp(a: string | null, b: string | null): string | null {
  if (a === null) {
    return b;
  }
  if (b === null) {
    return a;
  }
  return a >= b ? a : b;
}

function buildNodeMetrics(
  entries: readonly LogEntry[],
  topology: TopologyGraph,
): Readonly<Record<PipelineNodeId, NodeRuntimeMetrics>> {
  const accumulators = new Map<
    PipelineNodeId,
    {
      count: number;
      errorCount: number;
      warnCount: number;
      lastLatencyMs: number | null;
      lastSeenAt: string | null;
    }
  >();

  for (const spec of PIPELINE_NODES) {
    accumulators.set(spec.id, {
      count: 0,
      errorCount: 0,
      warnCount: 0,
      lastLatencyMs: null,
      lastSeenAt: null,
    });
  }

  for (const entry of entries) {
    const nodeId = resolvePipelineNode(entry.node, entry.service, entry.message);
    if (nodeId === null) {
      continue;
    }

    const acc = accumulators.get(nodeId);
    if (acc === undefined) {
      continue;
    }

    acc.count += 1;
    const rank = LogFilterEngine.severityRank(entry.level);
    if (rank >= 4) {
      acc.errorCount += 1;
    } else if (rank === 3) {
      acc.warnCount += 1;
    }

    if (entry.duration_ms !== null) {
      acc.lastLatencyMs = entry.duration_ms;
    }
    acc.lastSeenAt = pickNewerTimestamp(acc.lastSeenAt, entry.timestamp);
  }

  const topoMerged = new Map<
    PipelineNodeId,
    {
      count: number;
      errorCount: number;
      warnCount: number;
      latencyMs: number | null;
      lastSeenAt: string | null;
    }
  >();

  for (const node of topology.nodes) {
    const nodeId = resolvePipelineNode(node.id, node.label, node.role);
    if (nodeId === null) {
      continue;
    }

    const existing = topoMerged.get(nodeId) ?? {
      count: 0,
      errorCount: 0,
      warnCount: 0,
      latencyMs: null,
      lastSeenAt: null,
    };

    existing.count += node.requests_processed;
    existing.errorCount += node.error_count;
    existing.warnCount += node.warn_count;
    if (node.avg_latency_ms > 0) {
      existing.latencyMs =
        existing.latencyMs === null
          ? node.avg_latency_ms
          : Math.max(existing.latencyMs, node.avg_latency_ms);
    }
    existing.lastSeenAt = pickNewerTimestamp(existing.lastSeenAt, node.last_seen_at);
    topoMerged.set(nodeId, existing);
  }

  const result = createIdleMetricsMap();

  for (const spec of PIPELINE_NODES) {
    const fromEntries = accumulators.get(spec.id);
    const fromTopo = topoMerged.get(spec.id);

    const count = Math.max(fromEntries?.count ?? 0, fromTopo?.count ?? 0);
    const errorCount = Math.max(fromEntries?.errorCount ?? 0, fromTopo?.errorCount ?? 0);
    const warnCount = Math.max(fromEntries?.warnCount ?? 0, fromTopo?.warnCount ?? 0);
    const lastLatencyMs = fromEntries?.lastLatencyMs ?? fromTopo?.latencyMs ?? null;
    const lastSeenAt = pickNewerTimestamp(
      fromEntries?.lastSeenAt ?? null,
      fromTopo?.lastSeenAt ?? null,
    );

    result[spec.id] = {
      count,
      errorCount,
      warnCount,
      lastLatencyMs,
      status: computeStatus(count, warnCount, errorCount),
      lastSeenAt,
    };
  }

  return result;
}

function countSeverity(entries: readonly LogEntry[]): {
  readonly errorCount: number;
  readonly warnCount: number;
} {
  let errorCount = 0;
  let warnCount = 0;

  for (const entry of entries) {
    const rank = LogFilterEngine.severityRank(entry.level);
    if (rank >= 4) {
      errorCount += 1;
    } else if (rank === 3) {
      warnCount += 1;
    }
  }

  return { errorCount, warnCount };
}

export class TerminalStore extends Store<TerminalState> {
  #nextTabNumber = 2;

  public constructor() {
    const primaryTab = createTab("tab-1", "Stream #1");

    super({
      activeView: "overview",
      connection: "polling",
      runtimeEnabled: true,
      logLevel: DEFAULT_LOG_LEVEL,
      outDirectory: "out",
      entries: [],
      traces: [],
      topology: EMPTY_TOPOLOGY,
      files: [],
      parsers: [],
      categories: [],
      services: [],
      tabs: [primaryTab],
      activeTabId: primaryTab.id,
      secondaryTabId: null,
      splitView: false,
      bookmarks: new Set<number>(),
      selectedTraceId: null,
      selectedLogId: null,
      drawerOpen: false,
      nodeMetrics: createIdleMetricsMap(),
      errorCount: 0,
      warnCount: 0,
      latestId: 0,
    });
  }

  public getActiveTab(): TerminalTabState {
    const activeId = this.get("activeTabId");
    const tabs = this.get("tabs");
    const found = tabs.find((tab) => tab.id === activeId);
    if (found !== undefined) {
      return found;
    }

    const first = tabs[0];
    if (first !== undefined) {
      return first;
    }

    return createTab("tab-1", "Stream #1");
  }

  public getSecondaryTab(): TerminalTabState | null {
    const secondaryId = this.get("secondaryTabId");
    if (secondaryId === null) {
      return null;
    }
    return this.getTab(secondaryId);
  }

  public getTab(id: string): TerminalTabState | null {
    return this.get("tabs").find((tab) => tab.id === id) ?? null;
  }

  public getSelectedLog(): LogEntry | null {
    const selectedId = this.get("selectedLogId");
    if (selectedId === null) {
      return null;
    }
    return this.get("entries").find((entry) => entry.id === selectedId) ?? null;
  }

  public getSelectedTrace(): ProcessTrace | null {
    const selectedId = this.get("selectedTraceId");
    if (selectedId === null) {
      return null;
    }
    return this.get("traces").find((trace) => trace.request_id === selectedId) ?? null;
  }

  public setConnection(connection: ConnectionState): void {
    this.set("connection", connection);
  }

  public setRuntimeEnabled(enabled: boolean): void {
    const currentConnection = this.get("connection");
    const nextConnection: ConnectionState = !enabled
      ? "paused"
      : currentConnection === "paused"
        ? "polling"
        : currentConnection;

    this.update({
      runtimeEnabled: enabled,
      connection: nextConnection,
    });
  }

  public setLogLevel(logLevel: LogLevelView): void {
    this.set("logLevel", logLevel);
  }

  public ingestEntries(incoming: readonly LogEntry[], isInitial = false): number {
    if (incoming.length === 0 && !isInitial) {
      return 0;
    }

    const existing = isInitial ? [] : this.get("entries");
    const byId = new Map<number, LogEntry>();

    for (const entry of existing) {
      byId.set(entry.id, entry);
    }

    let addedCount = 0;
    for (const entry of incoming) {
      if (!byId.has(entry.id)) {
        addedCount += 1;
      }
      byId.set(entry.id, entry);
    }

    const sorted = Array.from(byId.values()).sort((left, right) => left.id - right.id);
    const trimmed =
      sorted.length > MAX_STORED_ENTRIES
        ? sorted.slice(sorted.length - MAX_STORED_ENTRIES)
        : sorted;

    let latestId = this.get("latestId");
    const lastEntry = trimmed[trimmed.length - 1];
    if (lastEntry !== undefined && lastEntry.id > latestId) {
      latestId = lastEntry.id;
    }

    const { errorCount, warnCount } = countSeverity(trimmed);
    const nodeMetrics = buildNodeMetrics(trimmed, this.get("topology"));

    let nextTabs = this.get("tabs");
    if (!isInitial && addedCount > 0) {
      const hasPausedTab = nextTabs.some((tab) => tab.paused);
      if (hasPausedTab) {
        nextTabs = nextTabs.map((tab) =>
          tab.paused ? { ...tab, bufferedCount: tab.bufferedCount + addedCount } : tab,
        );
      }
    }

    this.update({
      entries: trimmed,
      latestId,
      errorCount,
      warnCount,
      nodeMetrics,
      tabs: nextTabs,
    });

    return addedCount;
  }

  public setStatus(status: StatusResponse): void {
    const currentConnection = this.get("connection");
    const nextConnection: ConnectionState = !status.enabled
      ? "paused"
      : currentConnection === "paused"
        ? "polling"
        : currentConnection;

    this.update({
      runtimeEnabled: status.enabled,
      connection: nextConnection,
      logLevel: status.log_level,
      outDirectory: status.out_directory,
      categories: status.categories,
      services: status.services,
      parsers: status.parsers,
      errorCount: Math.max(status.error_count, countSeverity(this.get("entries")).errorCount),
      warnCount: Math.max(status.warn_count, countSeverity(this.get("entries")).warnCount),
    });
  }

  public setTraces(traces: readonly ProcessTrace[], topology: TopologyGraph): void {
    const currentSelected = this.get("selectedTraceId");
    const stillExists =
      currentSelected !== null && traces.some((trace) => trace.request_id === currentSelected);
    const nextSelected = stillExists ? currentSelected : (traces[0]?.request_id ?? null);

    this.update({
      traces,
      topology,
      selectedTraceId: nextSelected,
      nodeMetrics: buildNodeMetrics(this.get("entries"), topology),
    });
  }

  public setFiles(files: readonly DiscoveredFile[]): void {
    this.set("files", files);
  }

  public setActiveView(view: ViewId): void {
    this.set("activeView", view);
  }

  public addTab(initial?: Partial<Omit<TerminalTabState, "id">>): TerminalTabState {
    const tabNumber = this.#nextTabNumber;
    this.#nextTabNumber += 1;

    const newTab = createTab(`tab-${tabNumber}`, `Stream #${tabNumber}`, initial);
    const nextTabs = [...this.get("tabs"), newTab];

    this.update({
      tabs: nextTabs,
      activeTabId: newTab.id,
    });

    return newTab;
  }

  public closeTab(id: string): void {
    const currentTabs = this.get("tabs");
    if (currentTabs.length <= 1) {
      return;
    }

    const index = currentTabs.findIndex((tab) => tab.id === id);
    if (index === -1) {
      return;
    }

    const nextTabs = currentTabs.filter((tab) => tab.id !== id);
    const fallbackTab = nextTabs[Math.min(index, nextTabs.length - 1)] ?? nextTabs[0];
    if (fallbackTab === undefined) {
      return;
    }

    const currentActive = this.get("activeTabId");
    const nextActive = currentActive === id ? fallbackTab.id : currentActive;

    let nextSecondary = this.get("secondaryTabId");
    let nextSplit = this.get("splitView");

    if (nextSecondary === id) {
      const replacement = nextTabs.find((tab) => tab.id !== nextActive) ?? null;
      nextSecondary = replacement?.id ?? null;
      if (nextSecondary === null) {
        nextSplit = false;
      }
    } else if (nextSecondary === nextActive) {
      const replacement = nextTabs.find((tab) => tab.id !== nextActive) ?? null;
      nextSecondary = replacement?.id ?? null;
      if (nextSecondary === null) {
        nextSplit = false;
      }
    }

    this.update({
      tabs: nextTabs,
      activeTabId: nextActive,
      secondaryTabId: nextSecondary,
      splitView: nextSplit,
    });
  }

  public activateTab(id: string): void {
    const tabs = this.get("tabs");
    if (!tabs.some((tab) => tab.id === id)) {
      return;
    }

    const currentSecondary = this.get("secondaryTabId");
    if (this.get("splitView") && currentSecondary === id) {
      const previousActive = this.get("activeTabId");
      this.update({
        activeTabId: id,
        secondaryTabId: previousActive !== id ? previousActive : null,
      });
      return;
    }

    this.set("activeTabId", id);
  }

  public setSecondaryTab(id: string | null): void {
    if (id === null) {
      this.update({ secondaryTabId: null, splitView: false });
      return;
    }

    if (!this.get("tabs").some((tab) => tab.id === id)) {
      return;
    }

    this.set("secondaryTabId", id);
  }

  public updateTab(id: string, patch: Partial<Omit<TerminalTabState, "id">>): void {
    const tabs = this.get("tabs");
    let changed = false;

    const nextTabs = tabs.map((tab) => {
      if (tab.id !== id) {
        return tab;
      }

      changed = true;
      const resumed = tab.paused && patch.paused === false;
      return {
        ...tab,
        ...patch,
        bufferedCount: resumed ? 0 : (patch.bufferedCount ?? tab.bufferedCount),
      };
    });

    if (changed) {
      this.set("tabs", nextTabs);
    }
  }

  public toggleSplitView(): void {
    const currentlySplit = this.get("splitView");
    if (currentlySplit) {
      this.set("splitView", false);
      return;
    }

    const tabs = this.get("tabs");
    const activeId = this.get("activeTabId");
    const existingSecondary = tabs.find((tab) => tab.id !== activeId);

    if (existingSecondary !== undefined) {
      this.update({
        splitView: true,
        secondaryTabId: existingSecondary.id,
      });
      return;
    }

    const tabNumber = this.#nextTabNumber;
    this.#nextTabNumber += 1;
    const secondTab = createTab(`tab-${tabNumber}`, `Stream #${tabNumber}`);

    this.update({
      tabs: [...tabs, secondTab],
      splitView: true,
      secondaryTabId: secondTab.id,
    });
  }

  public toggleBookmark(logId: number): boolean {
    const next = new Set(this.get("bookmarks"));
    let bookmarked: boolean;

    if (next.has(logId)) {
      next.delete(logId);
      bookmarked = false;
    } else {
      next.add(logId);
      bookmarked = true;
    }

    this.set("bookmarks", next);
    return bookmarked;
  }

  public openTrace(requestId: string): void {
    this.update({
      selectedTraceId: requestId,
      activeView: "traces",
    });
  }

  public openLogInspector(logId: number): void {
    this.update({
      selectedLogId: logId,
      drawerOpen: true,
    });
  }

  public closeInspector(): void {
    this.set("drawerOpen", false);
  }

  public openServiceInTerminal(serviceOrNode: string): void {
    const activeTab = this.getActiveTab();
    this.updateTab(activeTab.id, {
      category: "all",
      service: serviceOrNode,
      file: "",
      requestId: "",
      paused: false,
      bufferedCount: 0,
    });
    this.setActiveView("terminal");
  }

  public openFileInTerminal(relativePath: string): void {
    const activeTab = this.getActiveTab();
    this.updateTab(activeTab.id, {
      category: "all",
      service: "",
      file: relativePath,
      requestId: "",
      paused: false,
      bufferedCount: 0,
    });
    this.setActiveView("terminal");
  }

  public openTraceInTerminal(requestId: string): void {
    const activeTab = this.getActiveTab();
    this.updateTab(activeTab.id, {
      category: "all",
      service: "",
      file: "",
      requestId,
      paused: false,
      bufferedCount: 0,
    });
    this.setActiveView("terminal");
  }

  public clearSimulatedEntries(): void {
    const remaining = this.get("entries").filter((entry) => !entry.simulated);
    const { errorCount, warnCount } = countSeverity(remaining);
    const selectedLogId = this.get("selectedLogId");
    const selectedStillPresent =
      selectedLogId !== null && remaining.some((entry) => entry.id === selectedLogId);

    this.update({
      entries: remaining,
      errorCount,
      warnCount,
      nodeMetrics: buildNodeMetrics(remaining, this.get("topology")),
      selectedLogId: selectedStillPresent ? selectedLogId : null,
      drawerOpen: selectedStillPresent ? this.get("drawerOpen") : false,
    });
  }
}
