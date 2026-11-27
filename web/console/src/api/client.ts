import { parseCliSchema } from "./cliSchema";
import type {
  AlertsResponse,
  CapabilitiesResponse,
  CliSchema,
  FilesResponse,
  FleetTerminalsResponse,
  HealthServicesResponse,
  LogLevelView,
  LogQuery,
  LogQueryResponse,
  SimulateResponse,
  SimulationScenario,
  StatusResponse,
  ToggleResponse,
  TraceDetailResponse,
  TracesResponse,
} from "./types";

export class ApiError extends Error {
  public readonly status: number;
  public readonly path: string;

  constructor(status: number, path: string, message: string) {
    super(message);
    this.name = "ApiError";
    this.status = status;
    this.path = path;
  }
}

export interface SafeStorage {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
  removeItem(key: string): void;
}

export function buildSafeStorage(): SafeStorage {
  const memory = new Map<string, string>();
  let storage: Storage | null = null;

  try {
    if (typeof window !== "undefined" && window.localStorage) {
      const probeKey = "__facepay_console_probe__";
      window.localStorage.setItem(probeKey, "1");
      window.localStorage.removeItem(probeKey);
      storage = window.localStorage;
    }
  } catch {
    storage = null;
  }

  return {
    getItem(key: string): string | null {
      if (storage) {
        try {
          return storage.getItem(key);
        } catch {
          return memory.get(key) ?? null;
        }
      }
      return memory.get(key) ?? null;
    },
    setItem(key: string, value: string): void {
      if (storage) {
        try {
          storage.setItem(key, value);
          return;
        } catch {
          // Fall back to in-memory store if quota is exceeded.
        }
      }
      memory.set(key, value);
    },
    removeItem(key: string): void {
      if (storage) {
        try {
          storage.removeItem(key);
        } catch {
          // Ignore storage errors.
        }
      }
      memory.delete(key);
    },
  };
}

export function createCliWebSocketUrl(wsPath = "/ws/v1/cli"): string {
  if (typeof window === "undefined") {
    return `ws://127.0.0.1:8086${wsPath}`;
  }
  const protocol = window.location.protocol === "https:" ? "wss:" : "ws:";
  const normalized = wsPath.startsWith("/") ? wsPath : `/${wsPath}`;
  return `${protocol}//${window.location.host}${normalized}`;
}

export class ConsoleApiClient {
  private readonly baseUrl: string;

  constructor(baseUrl = "") {
    this.baseUrl = baseUrl.replace(/\/$/, "");
  }

  public async getStatus(signal?: AbortSignal): Promise<StatusResponse> {
    return this.requestJson<StatusResponse>("/api/v1/status", { signal });
  }

  public async toggleIngestion(enabled: boolean): Promise<ToggleResponse> {
    return this.requestJson<ToggleResponse>("/api/v1/toggle", {
      method: "POST",
      body: JSON.stringify({ enabled }),
    });
  }

  public async queryLogs(query: LogQuery = {}, signal?: AbortSignal): Promise<LogQueryResponse> {
    const params = this.buildQueryParams(query);
    const suffix = params.toString();
    const path = suffix ? `/api/v1/logs?${suffix}` : "/api/v1/logs";
    return this.requestJson<LogQueryResponse>(path, { signal });
  }

  public async getTraces(signal?: AbortSignal): Promise<TracesResponse> {
    return this.requestJson<TracesResponse>("/api/v1/traces", { signal });
  }

  public async getTraceDetail(
    requestId: string,
    signal?: AbortSignal,
  ): Promise<TraceDetailResponse> {
    const encoded = encodeURIComponent(requestId);
    return this.requestJson<TraceDetailResponse>(`/api/v1/traces/${encoded}`, {
      signal,
    });
  }

  public async getFiles(signal?: AbortSignal): Promise<FilesResponse> {
    return this.requestJson<FilesResponse>("/api/v1/files", { signal });
  }

  public buildExportUrl(query: LogQuery = {}): string {
    const params = this.buildQueryParams(query);
    const suffix = params.toString();
    return suffix ? `${this.baseUrl}/api/v1/export?${suffix}` : `${this.baseUrl}/api/v1/export`;
  }

  public async getLogLevel(signal?: AbortSignal): Promise<LogLevelView> {
    return this.requestJson<LogLevelView>("/api/v1/log-level", { signal });
  }

  public async setLogLevel(
    level: string,
    scope?: "local" | "docker" | "both",
  ): Promise<LogLevelView> {
    return this.requestJson<LogLevelView>("/api/v1/log-level", {
      method: "POST",
      body: JSON.stringify({ level, scope }),
    });
  }

  public async simulate(scenario: SimulationScenario): Promise<SimulateResponse> {
    return this.requestJson<SimulateResponse>("/api/v1/simulate", {
      method: "POST",
      body: JSON.stringify({ scenario }),
    });
  }

  public async clearSimulated(): Promise<SimulateResponse> {
    return this.requestJson<SimulateResponse>("/api/v1/simulate/clear", {
      method: "POST",
    });
  }

  public async getCapabilities(signal?: AbortSignal): Promise<CapabilitiesResponse> {
    return this.requestJson<CapabilitiesResponse>("/api/v1/capabilities", {
      signal,
    });
  }

  public async getCliSchema(signal?: AbortSignal): Promise<CliSchema> {
    return parseCliSchema(await this.requestJson<unknown>("/api/v1/cli/schema", { signal }));
  }

  public async getHealthServices(signal?: AbortSignal): Promise<HealthServicesResponse> {
    return this.requestJson<HealthServicesResponse>("/api/v1/health/services", {
      signal,
    });
  }

  public async getAlerts(signal?: AbortSignal): Promise<AlertsResponse> {
    return this.requestJson<AlertsResponse>("/api/v1/metrics/alerts", { signal });
  }

  public async getFleetTerminals(
    tenantId?: string,
    signal?: AbortSignal,
  ): Promise<FleetTerminalsResponse> {
    const trimmed = tenantId?.trim();
    const path = trimmed
      ? `/api/v1/fleet/terminals?tenant_id=${encodeURIComponent(trimmed)}`
      : "/api/v1/fleet/terminals";
    return this.requestJson<FleetTerminalsResponse>(path, { signal });
  }

  private buildQueryParams(query: LogQuery): URLSearchParams {
    const params = new URLSearchParams();
    if (query.category && query.category !== "all") {
      params.set("category", query.category);
    }
    if (query.service && query.service !== "all") {
      params.set("service", query.service);
    }
    if (query.level && query.level !== "all") {
      params.set("level", query.level);
    }
    if (query.min_level && query.min_level !== "all") {
      params.set("min_level", query.min_level);
    }
    if (query.request_id) {
      params.set("request_id", query.request_id);
    }
    if (query.search) {
      params.set("search", query.search);
    }
    if (query.file) {
      params.set("file", query.file);
    }
    if (typeof query.limit === "number") {
      params.set("limit", String(query.limit));
    }
    if (typeof query.after_id === "number") {
      params.set("after_id", String(query.after_id));
    }
    if (query.format) {
      params.set("format", query.format);
    }
    return params;
  }

  private async requestJson<T>(path: string, init: RequestInit = {}): Promise<T> {
    const headers = new Headers(init.headers);
    if (init.body !== undefined && !headers.has("Content-Type")) {
      headers.set("Content-Type", "application/json");
    }
    headers.set("Accept", "application/json");

    const response = await fetch(`${this.baseUrl}${path}`, {
      ...init,
      headers,
    });

    if (!response.ok) {
      let detail = response.statusText || "Request failed";
      try {
        const text = await response.text();
        if (text.trim().length > 0) {
          detail = text.slice(0, 240);
        }
      } catch {
        // Ignore response body read error.
      }
      throw new ApiError(response.status, path, `${response.status}: ${detail}`);
    }

    return (await response.json()) as T;
  }
}

export const consoleApi = new ConsoleApiClient();
