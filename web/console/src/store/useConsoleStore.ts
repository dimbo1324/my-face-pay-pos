import { create } from "zustand";
import { consoleApi } from "@/api/client";
import type {
  AlertsResponse,
  CapabilitiesResponse,
  CliSchema,
  DiscoveredFile,
  FleetTerminalsResponse,
  HealthServicesResponse,
  LogEntry,
  ProcessTrace,
  SimulationScenario,
  StatusResponse,
  StreamEvent,
  TopologyGraph,
} from "@/api/types";
import type { Locale } from "@/i18n/types";
import {
  createDefaultTab,
  type LogTabState,
  mergeEntriesRingBuffer,
  normalizeTabTitle,
} from "./logFilter";
import {
  applyPreferencesToDocument,
  type ConsoleBrand,
  type ConsoleTheme,
  clampFontSize,
  type DarkThemeId,
  type EnvPreviewMode,
  isDarkTheme,
  type LightThemeId,
  loadPreferences,
  type MonoFontId,
  savePreferences,
  THEME_LIST,
  type UiFontId,
} from "./preferences";

export type ConnectionState = "live" | "polling" | "paused" | "offline";

export const WORKSPACE_COUNT = 5;
export const SLIDE_OVERVIEW = 0;
export const SLIDE_LOGS = 1;
export const SLIDE_PIPELINE = 2;
export const SLIDE_FLEET = 3;
export const SLIDE_CLI = 4;

export const MAX_RING_ENTRIES = 6000;
export const STREAM_URL = "/api/v1/stream";
export const STREAM_EVENT_KINDS = ["entries", "simulation", "cleared"] as const;
const SSE_RECONNECT_MS = 3000;
const FALLBACK_POLL_MS = 2500;
const AUX_POLL_MS = 5000;

interface RealtimeHandles {
  eventSource: EventSource | null;
  reconnectTimer: ReturnType<typeof setTimeout> | null;
  fallbackTimer: ReturnType<typeof setInterval> | null;
  auxTimer: ReturnType<typeof setInterval> | null;
  active: boolean;
  streamOpen: boolean;
}

const handles: RealtimeHandles = {
  eventSource: null,
  reconnectTimer: null,
  fallbackTimer: null,
  auxTimer: null,
  active: false,
  streamOpen: false,
};

let tabSequence = 2;

export interface ConsoleStoreState {
  // Preferences
  theme: ConsoleTheme;
  lastDark: DarkThemeId;
  lastLight: LightThemeId;
  brand: ConsoleBrand;
  locale: Locale;
  fontSize: number;
  monoFont: MonoFontId;
  uiFont: UiFontId;
  blocksMode: boolean;
  envPreviewMode: EnvPreviewMode;
  barsPinned: boolean;
  settingsOpen: boolean;

  // Orbital navigation
  activeSlide: number;
  mapOpen: boolean;
  commandPaletteOpen: boolean;
  maximized: boolean;

  // Real-time data
  connectionState: ConnectionState;
  entries: LogEntry[];
  latestId: number;
  status: StatusResponse | null;
  traces: ProcessTrace[];
  topology: TopologyGraph | null;
  files: DiscoveredFile[];
  capabilities: CapabilitiesResponse | null;
  cliSchema: CliSchema | null;
  cliSchemaError: string | null;
  healthServices: HealthServicesResponse | null;
  alerts: AlertsResponse | null;
  fleetTerminals: FleetTerminalsResponse | null;
  lastError: string | null;
  tracesError: string | null;
  filesError: string | null;

  // Multi-tab logs & cross-workspace pointers
  tabs: LogTabState[];
  activeTabId: string;
  secondaryTabId: string | null;
  splitMode: boolean;
  bookmarks: Set<number>;
  inspectedEntry: LogEntry | null;
  selectedTraceId: string | null;
  pendingReplayTraceId: string | null;
  pendingCliCommand: string | null;

  // Preference actions
  setTheme: (theme: ConsoleTheme) => void;
  toggleDarkLight: () => void;
  setBrand: (brand: ConsoleBrand) => void;
  setLocale: (locale: Locale) => void;
  setFontSize: (size: number) => void;
  setMonoFont: (font: MonoFontId) => void;
  setUiFont: (font: UiFontId) => void;
  setBarsPinned: (pinned: boolean) => void;
  setBlocksMode: (enabled: boolean) => void;
  setEnvPreviewMode: (mode: EnvPreviewMode) => void;
  setSettingsOpen: (open: boolean) => void;

  // Orbital actions
  setActiveSlide: (index: number) => void;
  setMapOpen: (open: boolean) => void;
  setCommandPaletteOpen: (open: boolean) => void;
  setMaximized: (maximized: boolean) => void;
  toggleMaximized: () => void;

  // Log tab & inspection actions
  addTab: (title?: string, overrides?: Partial<LogTabState>) => string;
  closeTab: (tabId: string) => void;
  renameTab: (tabId: string, title: string) => boolean;
  setActiveTab: (tabId: string) => void;
  setSecondaryTab: (tabId: string | null) => void;
  setSplitMode: (enabled: boolean) => void;
  updateTabFilter: (tabId: string, patch: Partial<LogTabState>) => void;
  toggleTabPause: (tabId: string) => void;
  toggleBookmark: (entryId: number) => void;
  setInspectedEntry: (entry: LogEntry | null) => void;
  setSelectedTraceId: (requestId: string | null) => void;
  consumePendingReplayTraceId: () => string | null;
  consumePendingCliCommand: () => string | null;

  // Cross-workspace navigation helpers
  openServiceInLogs: (service: string) => void;
  openTraceInTraces: (requestId: string) => void;
  openFileInLogs: (filePath: string) => void;
  replayTraceInPipeline: (requestId: string) => void;
  openCommandInCli: (commandLine: string) => void;

  // Backend & real-time actions
  startRealtime: () => void;
  stopRealtime: () => void;
  refreshAll: () => Promise<void>;
  toggleCapture: () => Promise<boolean>;
  runSimulation: (scenario: SimulationScenario) => Promise<void>;
  clearSimulation: () => Promise<void>;
}

const initialPrefs = loadPreferences();
applyPreferencesToDocument(initialPrefs);

function persistCurrentPrefs(state: ConsoleStoreState): void {
  savePreferences({
    theme: state.theme,
    lastDark: state.lastDark,
    lastLight: state.lastLight,
    brand: state.brand,
    locale: state.locale,
    fontSize: state.fontSize,
    monoFont: state.monoFont,
    uiFont: state.uiFont,
    blocksMode: state.blocksMode,
    envPreviewMode: state.envPreviewMode,
    barsPinned: state.barsPinned,
  });
  applyPreferencesToDocument(state, state.capabilities?.mode ?? state.envPreviewMode);
}

function describeFailure(reason: unknown): string {
  return reason instanceof Error ? reason.message : "Request failed";
}

function normalizeSlide(index: number): number {
  return ((Math.round(index) % WORKSPACE_COUNT) + WORKSPACE_COUNT) % WORKSPACE_COUNT;
}

export const useConsoleStore = create<ConsoleStoreState>((set, get) => {
  const ingestEntries = (incoming: LogEntry[]) => {
    if (incoming.length === 0) return;
    set((state) => {
      const merged = mergeEntriesRingBuffer(state.entries, incoming, MAX_RING_ENTRIES);
      const nextLatestId =
        merged.length > 0 ? (merged[merged.length - 1]?.id ?? state.latestId) : state.latestId;
      const updatedTabs = state.tabs.map((tab) =>
        tab.paused ? { ...tab, bufferedCount: tab.bufferedCount + incoming.length } : tab,
      );
      return {
        entries: merged,
        latestId: Math.max(state.latestId, nextLatestId),
        tabs: updatedTabs,
      };
    });
  };

  // Each optional endpoint lands on its own: a slow health probe (seconds when services are
  // down) must not hold back the CLI schema or the capabilities that the CLI socket waits for.
  const fetchOptionalEndpoints = async () => {
    await Promise.allSettled([
      consoleApi.getCapabilities().then((capabilities) => {
        set((state) => {
          applyPreferencesToDocument(state, capabilities.mode);
          return { capabilities };
        });
      }),
      consoleApi.getCliSchema().then(
        (cliSchema) => set({ cliSchema, cliSchemaError: null }),
        (error: unknown) =>
          set({ cliSchemaError: error instanceof Error ? error.message : String(error) }),
      ),
      consoleApi.getHealthServices().then((healthServices) => set({ healthServices })),
      consoleApi.getAlerts().then((alerts) => set({ alerts })),
      consoleApi.getFleetTerminals().then((fleetTerminals) => set({ fleetTerminals })),
    ]);
  };

  const fetchCoreEndpoints = async () => {
    const [statusRes, tracesRes, filesRes] = await Promise.allSettled([
      consoleApi.getStatus(),
      consoleApi.getTraces(),
      consoleApi.getFiles(),
    ]);

    set((state) => {
      const nextStatus = statusRes.status === "fulfilled" ? statusRes.value : state.status;
      let nextConn: ConnectionState = state.connectionState;
      if (nextStatus && !nextStatus.enabled) {
        nextConn = "paused";
      } else if (handles.streamOpen) {
        nextConn = "live";
      } else if (state.connectionState === "paused") {
        nextConn = "polling";
      }
      return {
        status: nextStatus,
        traces: tracesRes.status === "fulfilled" ? tracesRes.value.traces : state.traces,
        topology: tracesRes.status === "fulfilled" ? tracesRes.value.topology : state.topology,
        files: filesRes.status === "fulfilled" ? filesRes.value.files : state.files,
        tracesError: tracesRes.status === "rejected" ? describeFailure(tracesRes.reason) : null,
        filesError: filesRes.status === "rejected" ? describeFailure(filesRes.reason) : null,
        connectionState: nextConn,
      };
    });
  };

  const pollIncrementalLogs = async () => {
    try {
      const { latestId } = get();
      const res = await consoleApi.queryLogs({
        after_id: latestId > 0 ? latestId : undefined,
        limit: 500,
      });
      if (res.entries.length > 0) {
        ingestEntries(res.entries);
      }
      set((state) => ({
        latestId: Math.max(state.latestId, res.latest_id),
        connectionState: !res.enabled ? "paused" : handles.streamOpen ? "live" : "polling",
        lastError: null,
      }));
    } catch (err) {
      set((state) => ({
        connectionState: handles.streamOpen ? state.connectionState : "offline",
        lastError: err instanceof Error ? err.message : "Failed to poll logs",
      }));
    }
  };

  const startFallbackPolling = () => {
    if (handles.fallbackTimer) return;
    handles.fallbackTimer = setInterval(() => {
      if (!handles.active) return;
      void pollIncrementalLogs();
    }, FALLBACK_POLL_MS);
  };

  const stopFallbackPolling = () => {
    if (handles.fallbackTimer) {
      clearInterval(handles.fallbackTimer);
      handles.fallbackTimer = null;
    }
  };

  const handleStreamPayload = (raw: string) => {
    let payload: StreamEvent;
    try {
      payload = JSON.parse(raw) as StreamEvent;
    } catch {
      return;
    }
    if (payload.kind === "cleared") {
      set((state) => ({
        entries: state.entries.filter((entry) => !entry.simulated),
        latestId: Math.max(state.latestId, payload.latest_id),
      }));
      void fetchCoreEndpoints();
      return;
    }
    if (payload.new_entries && payload.new_entries.length > 0) {
      ingestEntries(payload.new_entries);
    }
    if (payload.kind === "simulation") {
      void fetchCoreEndpoints();
    }
  };

  const markPollingUnlessPaused = () => {
    set((state) => ({
      connectionState:
        state.connectionState === "paused" || (state.status && !state.status.enabled)
          ? "paused"
          : "polling",
    }));
  };

  const connectSse = () => {
    if (!handles.active) return;
    startFallbackPolling();
    if (typeof EventSource === "undefined") {
      markPollingUnlessPaused();
      return;
    }

    if (handles.eventSource) {
      handles.eventSource.close();
      handles.eventSource = null;
      handles.streamOpen = false;
    }

    const es = new EventSource(STREAM_URL);
    handles.eventSource = es;

    es.onopen = () => {
      if (handles.eventSource !== es) return;
      handles.streamOpen = true;
      stopFallbackPolling();
      set((state) => ({
        connectionState: state.status && !state.status.enabled ? "paused" : "live",
        lastError: null,
      }));
      void pollIncrementalLogs();
    };

    const onFrame = (event: MessageEvent<string>) => {
      if (handles.eventSource !== es) return;
      handleStreamPayload(event.data);
    };
    es.onmessage = onFrame;
    for (const kind of STREAM_EVENT_KINDS) {
      es.addEventListener(kind, onFrame as EventListener);
    }

    es.onerror = () => {
      if (handles.eventSource !== es) return;
      es.close();
      handles.eventSource = null;
      handles.streamOpen = false;
      markPollingUnlessPaused();
      startFallbackPolling();

      if (handles.reconnectTimer) {
        clearTimeout(handles.reconnectTimer);
      }
      handles.reconnectTimer = setTimeout(() => {
        handles.reconnectTimer = null;
        if (handles.active) {
          connectSse();
        }
      }, SSE_RECONNECT_MS);
    };
  };

  return {
    ...initialPrefs,
    settingsOpen: false,
    activeSlide: SLIDE_OVERVIEW,
    mapOpen: false,
    commandPaletteOpen: false,
    maximized: false,

    connectionState: "offline",
    entries: [],
    latestId: 0,
    status: null,
    traces: [],
    topology: null,
    files: [],
    capabilities: null,
    cliSchema: null,
    cliSchemaError: null,
    healthServices: null,
    alerts: null,
    fleetTerminals: null,
    lastError: null,
    tracesError: null,
    filesError: null,

    tabs: [createDefaultTab("tab-1", "All Logs")],
    activeTabId: "tab-1",
    secondaryTabId: null,
    splitMode: false,
    bookmarks: new Set<number>(),
    inspectedEntry: null,
    selectedTraceId: null,
    pendingReplayTraceId: null,
    pendingCliCommand: null,

    setTheme: (theme) => {
      const meta = THEME_LIST.find((t) => t.id === theme);
      set((state) => {
        const next: ConsoleStoreState = {
          ...state,
          theme,
          lastDark: isDarkTheme(theme) ? theme : state.lastDark,
          lastLight: isDarkTheme(theme) ? state.lastLight : theme,
          brand: meta ? meta.defaultBrand : state.brand,
        };
        persistCurrentPrefs(next);
        return next;
      });
    },

    toggleDarkLight: () => {
      const state = get();
      const target = isDarkTheme(state.theme) ? state.lastLight : state.lastDark;
      state.setTheme(target);
    },

    setBrand: (brand) => {
      set((state) => {
        const next = { ...state, brand };
        persistCurrentPrefs(next);
        return next;
      });
    },

    setLocale: (locale) => {
      set((state) => {
        const next = { ...state, locale };
        persistCurrentPrefs(next);
        return next;
      });
    },

    setFontSize: (size) => {
      const clamped = clampFontSize(size);
      set((state) => {
        const next = { ...state, fontSize: clamped };
        persistCurrentPrefs(next);
        return next;
      });
    },

    setMonoFont: (monoFont) => {
      set((state) => {
        const next = { ...state, monoFont };
        persistCurrentPrefs(next);
        return next;
      });
    },

    setUiFont: (uiFont) => {
      set((state) => {
        const next = { ...state, uiFont };
        persistCurrentPrefs(next);
        return next;
      });
    },

    setBarsPinned: (barsPinned) => {
      set((state) => {
        const next = { ...state, barsPinned };
        persistCurrentPrefs(next);
        return next;
      });
    },

    setBlocksMode: (blocksMode) => {
      set((state) => {
        const next = { ...state, blocksMode };
        persistCurrentPrefs(next);
        return next;
      });
    },

    setEnvPreviewMode: (envPreviewMode) => {
      set((state) => {
        const next = { ...state, envPreviewMode };
        persistCurrentPrefs(next);
        return next;
      });
    },

    setSettingsOpen: (settingsOpen) => set({ settingsOpen }),

    setActiveSlide: (index) => set({ activeSlide: normalizeSlide(index) }),

    setMapOpen: (mapOpen) => set({ mapOpen }),
    setCommandPaletteOpen: (commandPaletteOpen) => set({ commandPaletteOpen }),
    setMaximized: (maximized) => set({ maximized }),
    toggleMaximized: () => set((state) => ({ maximized: !state.maximized })),

    addTab: (title, overrides = {}) => {
      const id = `tab-${tabSequence++}`;
      const label = title ?? `Stream ${tabSequence - 1}`;
      const nextTab = createDefaultTab(id, label, overrides);
      set((state) => ({
        tabs: [...state.tabs, nextTab],
        activeTabId: id,
      }));
      return id;
    },

    closeTab: (tabId) => {
      set((state) => {
        if (state.tabs.length <= 1) return state;
        const closingIndex = state.tabs.findIndex((t) => t.id === tabId);
        if (closingIndex < 0) return state;
        const remaining = state.tabs.filter((t) => t.id !== tabId);
        const neighbour = remaining[Math.min(closingIndex, remaining.length - 1)];
        const fallbackId = neighbour?.id ?? state.activeTabId;
        return {
          tabs: remaining,
          activeTabId: state.activeTabId === tabId ? fallbackId : state.activeTabId,
          secondaryTabId: state.secondaryTabId === tabId ? null : state.secondaryTabId,
        };
      });
    },

    renameTab: (tabId, title) => {
      const normalized = normalizeTabTitle(title);
      if (!normalized) return false;
      set((state) => ({
        tabs: state.tabs.map((tab) => (tab.id === tabId ? { ...tab, title: normalized } : tab)),
      }));
      return true;
    },

    setActiveTab: (activeTabId) => set({ activeTabId }),
    setSecondaryTab: (secondaryTabId) => set({ secondaryTabId }),

    setSplitMode: (splitMode) => {
      set((state) => {
        if (!splitMode) {
          return { splitMode: false };
        }
        let secondaryId = state.secondaryTabId;
        let tabs = state.tabs;
        if (!secondaryId || secondaryId === state.activeTabId) {
          const existingOther = tabs.find((t) => t.id !== state.activeTabId);
          if (existingOther) {
            secondaryId = existingOther.id;
          } else {
            const created = createDefaultTab(`tab-${tabSequence++}`, "Secondary");
            tabs = [...tabs, created];
            secondaryId = created.id;
          }
        }
        return { splitMode: true, tabs, secondaryTabId: secondaryId };
      });
    },

    updateTabFilter: (tabId, patch) => {
      set((state) => ({
        tabs: state.tabs.map((tab) => (tab.id === tabId ? { ...tab, ...patch } : tab)),
      }));
    },

    toggleTabPause: (tabId) => {
      set((state) => ({
        tabs: state.tabs.map((tab) => {
          if (tab.id !== tabId) return tab;
          if (!tab.paused) {
            return {
              ...tab,
              paused: true,
              pausedSnapshot: [...state.entries],
              bufferedCount: 0,
            };
          }
          return {
            ...tab,
            paused: false,
            pausedSnapshot: [],
            bufferedCount: 0,
          };
        }),
      }));
    },

    toggleBookmark: (entryId) => {
      set((state) => {
        const next = new Set(state.bookmarks);
        if (next.has(entryId)) {
          next.delete(entryId);
        } else {
          next.add(entryId);
        }
        return { bookmarks: next };
      });
    },

    setInspectedEntry: (inspectedEntry) => set({ inspectedEntry }),
    setSelectedTraceId: (selectedTraceId) => set({ selectedTraceId }),

    consumePendingReplayTraceId: () => {
      const current = get().pendingReplayTraceId;
      if (current !== null) {
        set({ pendingReplayTraceId: null });
      }
      return current;
    },

    consumePendingCliCommand: () => {
      const current = get().pendingCliCommand;
      if (current !== null) {
        set({ pendingCliCommand: null });
      }
      return current;
    },

    openServiceInLogs: (service) => {
      const { activeTabId, updateTabFilter } = get();
      updateTabFilter(activeTabId, {
        service,
        category: "all",
        requestId: "",
        file: "",
      });
      set({ activeSlide: SLIDE_LOGS });
    },

    openTraceInTraces: (requestId) => {
      const { activeTabId, updateTabFilter } = get();
      updateTabFilter(activeTabId, { requestId });
      set({ selectedTraceId: requestId, activeSlide: SLIDE_LOGS });
    },

    openFileInLogs: (filePath) => {
      const { activeTabId, updateTabFilter } = get();
      updateTabFilter(activeTabId, { file: filePath });
      set({ activeSlide: SLIDE_LOGS });
    },

    replayTraceInPipeline: (requestId) => {
      set({
        selectedTraceId: requestId,
        pendingReplayTraceId: requestId,
        activeSlide: SLIDE_PIPELINE,
      });
    },

    openCommandInCli: (commandLine) => {
      set({
        pendingCliCommand: commandLine,
        activeSlide: SLIDE_CLI,
      });
    },

    startRealtime: () => {
      if (handles.active) return;
      handles.active = true;
      void get().refreshAll();
      connectSse();

      handles.auxTimer = setInterval(() => {
        if (!handles.active) return;
        void fetchCoreEndpoints();
        void fetchOptionalEndpoints();
      }, AUX_POLL_MS);
    },

    stopRealtime: () => {
      handles.active = false;
      handles.streamOpen = false;
      if (handles.eventSource) {
        handles.eventSource.close();
        handles.eventSource = null;
      }
      if (handles.reconnectTimer) {
        clearTimeout(handles.reconnectTimer);
        handles.reconnectTimer = null;
      }
      stopFallbackPolling();
      if (handles.auxTimer) {
        clearInterval(handles.auxTimer);
        handles.auxTimer = null;
      }
    },

    refreshAll: async () => {
      await Promise.allSettled([
        pollIncrementalLogs(),
        fetchCoreEndpoints(),
        fetchOptionalEndpoints(),
      ]);
    },

    toggleCapture: async () => {
      const currentEnabled = get().status?.enabled ?? true;
      const res = await consoleApi.toggleIngestion(!currentEnabled);
      set((state) => ({
        status: state.status ? { ...state.status, enabled: res.enabled } : state.status,
        connectionState: res.enabled ? (handles.streamOpen ? "live" : "polling") : "paused",
      }));
      return res.enabled;
    },

    runSimulation: async (scenario) => {
      if (scenario === "clear") {
        await get().clearSimulation();
        return;
      }
      await consoleApi.simulate(scenario);
      await Promise.allSettled([pollIncrementalLogs(), fetchCoreEndpoints()]);
    },

    clearSimulation: async () => {
      await consoleApi.clearSimulated();
      set((state) => ({
        entries: state.entries.filter((entry) => !entry.simulated),
      }));
      await fetchCoreEndpoints();
    },
  };
});
