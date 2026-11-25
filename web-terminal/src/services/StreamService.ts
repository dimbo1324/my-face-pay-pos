import type { ConnectionState, StreamEventPayload } from "../domain/types.ts";
import { API_ROUTES, ApiClient } from "./ApiClient.ts";
import { TerminalStore } from "./TerminalStore.ts";

export interface StreamServiceOptions {
  readonly pollIntervalMs?: number;
  readonly reconnectDelayMs?: number;
  readonly streamUrl?: string;
  readonly initialLogLimit?: number;
  readonly onConnectionChange?: (state: ConnectionState) => void;
  readonly onCleared?: () => void;
  readonly onError?: (error: unknown) => void;
}

export const SSE_EVENTS = {
  entries: "entries",
  simulation: "simulation",
  cleared: "cleared",
  log: "log",
} as const;

const DEFAULT_POLL_INTERVAL_MS = 2500;
const DEFAULT_RECONNECT_DELAY_MS = 3000;
const DEFAULT_INITIAL_LOG_LIMIT = 1000;
const DEFAULT_POLL_LOG_LIMIT = 500;
const METADATA_REFRESH_DEBOUNCE_MS = 250;

export class StreamService {
  readonly #api: ApiClient;
  readonly #store: TerminalStore;
  readonly #pollIntervalMs: number;
  readonly #reconnectDelayMs: number;
  readonly #streamUrl: string;
  readonly #initialLogLimit: number;
  readonly #onConnectionChange: ((state: ConnectionState) => void) | undefined;
  readonly #onCleared: (() => void) | undefined;
  readonly #onError: ((error: unknown) => void) | undefined;

  #eventSource: EventSource | null = null;
  #pollTimer: ReturnType<typeof setInterval> | null = null;
  #reconnectTimer: ReturnType<typeof setTimeout> | null = null;
  #traceRefreshTimer: ReturnType<typeof setTimeout> | null = null;
  #abortController: AbortController | null = null;
  #started = false;
  #sseConnected = false;
  #pollInFlight = false;

  public constructor(
    api: ApiClient,
    store: TerminalStore,
    options?: StreamServiceOptions,
  ) {
    this.#api = api;
    this.#store = store;
    this.#pollIntervalMs = options?.pollIntervalMs ?? DEFAULT_POLL_INTERVAL_MS;
    this.#reconnectDelayMs = options?.reconnectDelayMs ?? DEFAULT_RECONNECT_DELAY_MS;
    this.#streamUrl = options?.streamUrl ?? API_ROUTES.stream;
    this.#initialLogLimit = options?.initialLogLimit ?? DEFAULT_INITIAL_LOG_LIMIT;
    this.#onConnectionChange = options?.onConnectionChange;
    this.#onCleared = options?.onCleared;
    this.#onError = options?.onError;
  }

  public start(): void {
    if (this.#started) {
      return;
    }

    this.#started = true;
    this.#abortController = new AbortController();

    void this.refreshAll();
    this.#connectSse();

    this.#pollTimer = setInterval(() => {
      void this.pollIncremental();
    }, this.#pollIntervalMs);
  }

  public stop(): void {
    this.#started = false;
    this.#sseConnected = false;

    if (this.#pollTimer !== null) {
      clearInterval(this.#pollTimer);
      this.#pollTimer = null;
    }

    if (this.#reconnectTimer !== null) {
      clearTimeout(this.#reconnectTimer);
      this.#reconnectTimer = null;
    }

    if (this.#traceRefreshTimer !== null) {
      clearTimeout(this.#traceRefreshTimer);
      this.#traceRefreshTimer = null;
    }

    this.#closeSse();

    if (this.#abortController !== null) {
      this.#abortController.abort();
      this.#abortController = null;
    }
  }

  public async refreshAll(): Promise<void> {
    const signal = this.#abortController?.signal;

    try {
      const [status, logs, tracesResponse, filesResponse] = await Promise.all([
        this.#api.getStatus(signal),
        this.#api.getLogs({ limit: this.#initialLogLimit }, signal),
        this.#api.getTraces(signal),
        this.#api.getFiles(signal),
      ]);

      this.#store.setStatus(status);
      this.#store.ingestEntries(logs.entries, true);
      this.#store.setTraces(tracesResponse.traces, tracesResponse.topology);
      this.#store.setFiles(filesResponse.files);

      this.#syncConnectionState(true);
    } catch (error) {
      if (StreamService.#isAbortError(error)) {
        return;
      }

      this.#setConnection("offline");
      this.#onError?.(error);
    }
  }

  public async pollIncremental(): Promise<void> {
    if (!this.#started || this.#pollInFlight || this.#sseConnected) {
      return;
    }

    this.#pollInFlight = true;
    const signal = this.#abortController?.signal;

    try {
      const afterId = this.#store.get("latestId");
      const [status, logs, tracesResponse] = await Promise.all([
        this.#api.getStatus(signal),
        this.#api.getLogs({ afterId, limit: DEFAULT_POLL_LOG_LIMIT }, signal),
        this.#api.getTraces(signal),
      ]);

      this.#store.setStatus(status);

      if (logs.entries.length > 0) {
        this.#store.ingestEntries(logs.entries, false);
      }

      this.#store.setTraces(tracesResponse.traces, tracesResponse.topology);
      this.#syncConnectionState(true);
    } catch (error) {
      if (StreamService.#isAbortError(error)) {
        return;
      }

      this.#setConnection("offline");
      this.#onError?.(error);
    } finally {
      this.#pollInFlight = false;
    }
  }

  #connectSse(): void {
    if (!this.#started || typeof EventSource === "undefined") {
      return;
    }

    this.#closeSse();

    const source = new EventSource(this.#streamUrl);
    this.#eventSource = source;

    source.onopen = (): void => {
      this.#sseConnected = true;
      this.#syncConnectionState(true);
    };

    source.onerror = (): void => {
      this.#sseConnected = false;
      this.#closeSse();
      this.#syncConnectionState(true);

      if (this.#started && this.#reconnectTimer === null) {
        this.#reconnectTimer = setTimeout(() => {
          this.#reconnectTimer = null;
          this.#connectSse();
        }, this.#reconnectDelayMs);
      }
    };

    const handleEvent = (event: MessageEvent<string>): void => {
      this.#handleStreamMessage(event.type, event.data);
    };

    source.onmessage = handleEvent;
    source.addEventListener(SSE_EVENTS.entries, handleEvent as EventListener);
    source.addEventListener(SSE_EVENTS.simulation, handleEvent as EventListener);
    source.addEventListener(SSE_EVENTS.cleared, handleEvent as EventListener);
    source.addEventListener(SSE_EVENTS.log, handleEvent as EventListener);
  }

  #closeSse(): void {
    if (this.#eventSource !== null) {
      this.#eventSource.close();
      this.#eventSource = null;
    }
  }

  #handleStreamMessage(eventType: string, rawData: string): void {
    if (rawData.trim().length === 0) {
      return;
    }

    let payload: StreamEventPayload;
    try {
      payload = JSON.parse(rawData) as StreamEventPayload;
    } catch {
      return;
    }

    if (eventType === SSE_EVENTS.cleared || payload.kind === SSE_EVENTS.cleared) {
      this.#store.clearSimulatedEntries();
      this.#onCleared?.();
      this.#scheduleMetadataRefresh();
      return;
    }

    if (Array.isArray(payload.new_entries) && payload.new_entries.length > 0) {
      this.#store.ingestEntries(payload.new_entries, false);
      this.#scheduleMetadataRefresh();
    }
  }

  #scheduleMetadataRefresh(): void {
    if (this.#traceRefreshTimer !== null || !this.#started) {
      return;
    }

    this.#traceRefreshTimer = setTimeout(() => {
      this.#traceRefreshTimer = null;
      void this.#refreshTracesAndStatus();
    }, METADATA_REFRESH_DEBOUNCE_MS);
  }

  async #refreshTracesAndStatus(): Promise<void> {
    const signal = this.#abortController?.signal;

    try {
      const [status, tracesResponse, filesResponse] = await Promise.all([
        this.#api.getStatus(signal),
        this.#api.getTraces(signal),
        this.#api.getFiles(signal),
      ]);

      this.#store.setStatus(status);
      this.#store.setTraces(tracesResponse.traces, tracesResponse.topology);
      this.#store.setFiles(filesResponse.files);
    } catch (error) {
      if (!StreamService.#isAbortError(error)) {
        this.#onError?.(error);
      }
    }
  }

  #syncConnectionState(httpReachable: boolean): void {
    let next: ConnectionState;
    if (!httpReachable) {
      next = "offline";
    } else if (!this.#store.get("runtimeEnabled")) {
      next = "paused";
    } else if (this.#sseConnected) {
      next = "live";
    } else {
      next = "polling";
    }

    this.#setConnection(next);
  }

  #setConnection(next: ConnectionState): void {
    const prev = this.#store.get("connection");
    if (prev !== next) {
      this.#store.setConnection(next);
      this.#onConnectionChange?.(next);
    }
  }

  static #isAbortError(error: unknown): boolean {
    return error instanceof Error && error.name === "AbortError";
  }
}
