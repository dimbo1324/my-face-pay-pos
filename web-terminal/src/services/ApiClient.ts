import type {
  ExportFormat,
  FilesResponse,
  LogLevelName,
  LogLevelScope,
  LogLevelView,
  LogQueryParams,
  LogQueryResponse,
  SimulateResponse,
  SimulationScenario,
  StatusResponse,
  TerminalTabState,
  ToggleResponse,
  TraceDetailResponse,
  TracesResponse,
} from "../domain/types.ts";

export class ApiError extends Error {
  public readonly status: number;
  public readonly endpoint: string;

  public constructor(endpoint: string, status: number, message: string) {
    super(message);
    this.name = "ApiError";
    this.status = status;
    this.endpoint = endpoint;
  }
}

export type FetchLike = (input: string, init?: RequestInit) => Promise<Response>;

interface ErrorEnvelope {
  readonly error?: unknown;
}

export class ApiClient {
  readonly #baseUrl: string;
  readonly #fetch: FetchLike;

  public constructor(baseUrl = "", fetchImpl?: FetchLike) {
    this.#baseUrl = baseUrl.replace(/\/+$/, "");
    this.#fetch = fetchImpl ?? ((input, init) => globalThis.fetch(input, init));
  }

  public getStatus(signal?: AbortSignal): Promise<StatusResponse> {
    return this.#requestJson<StatusResponse>("/api/v1/status", { method: "GET" }, signal);
  }

  public getLogs(params?: LogQueryParams, signal?: AbortSignal): Promise<LogQueryResponse> {
    const query = new URLSearchParams();

    if (params !== undefined) {
      if (params.category !== undefined && params.category !== "all") {
        query.set("category", params.category);
      }
      if (params.service !== undefined && params.service.trim().length > 0) {
        query.set("service", params.service.trim());
      }
      if (params.level !== undefined && params.level !== "ALL") {
        query.set("level", params.level);
      }
      if (params.requestId !== undefined && params.requestId.trim().length > 0) {
        query.set("request_id", params.requestId.trim());
      }
      if (params.search !== undefined && params.search.trim().length > 0) {
        query.set("search", params.search.trim());
      }
      if (params.file !== undefined && params.file.trim().length > 0) {
        query.set("file", params.file.trim());
      }
      if (params.limit !== undefined && params.limit > 0) {
        query.set("limit", String(Math.floor(params.limit)));
      }
      if (params.afterId !== undefined && params.afterId > 0) {
        query.set("after_id", String(Math.floor(params.afterId)));
      }
    }

    const suffix = query.toString();
    const path = suffix.length > 0 ? `/api/v1/logs?${suffix}` : "/api/v1/logs";
    return this.#requestJson<LogQueryResponse>(path, { method: "GET" }, signal);
  }

  public getTraces(signal?: AbortSignal): Promise<TracesResponse> {
    return this.#requestJson<TracesResponse>("/api/v1/traces", { method: "GET" }, signal);
  }

  public getTraceDetail(requestId: string, signal?: AbortSignal): Promise<TraceDetailResponse> {
    const encoded = encodeURIComponent(requestId);
    return this.#requestJson<TraceDetailResponse>(
      `/api/v1/traces/${encoded}`,
      { method: "GET" },
      signal,
    );
  }

  public getFiles(signal?: AbortSignal): Promise<FilesResponse> {
    return this.#requestJson<FilesResponse>("/api/v1/files", { method: "GET" }, signal);
  }

  public getLogLevel(signal?: AbortSignal): Promise<LogLevelView> {
    return this.#requestJson<LogLevelView>("/api/v1/log-level", { method: "GET" }, signal);
  }

  public setLogLevel(
    level: LogLevelName,
    scope: LogLevelScope = "both",
    signal?: AbortSignal,
  ): Promise<LogLevelView> {
    return this.#requestJson<LogLevelView>(
      "/api/v1/log-level",
      {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ level, scope }),
      },
      signal,
    );
  }

  public setRuntimeEnabled(enabled: boolean, signal?: AbortSignal): Promise<ToggleResponse> {
    return this.#requestJson<ToggleResponse>(
      "/api/v1/toggle",
      {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ enabled }),
      },
      signal,
    );
  }

  public simulate(scenario: SimulationScenario, signal?: AbortSignal): Promise<SimulateResponse> {
    return this.#requestJson<SimulateResponse>(
      "/api/v1/simulate",
      {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ scenario }),
      },
      signal,
    );
  }

  public clearSimulation(signal?: AbortSignal): Promise<SimulateResponse> {
    return this.#requestJson<SimulateResponse>(
      "/api/v1/simulate/clear",
      {
        method: "POST",
        headers: { "Content-Type": "application/json" },
      },
      signal,
    );
  }

  public buildExportUrl(format: ExportFormat, tab: TerminalTabState): string {
    const query = new URLSearchParams();
    query.set("format", format);

    if (tab.category !== "all") {
      query.set("category", tab.category);
    }
    if (tab.service.trim().length > 0 && tab.service.trim().toLowerCase() !== "all") {
      query.set("service", tab.service.trim());
    }
    if (tab.level !== "ALL") {
      query.set("level", tab.level);
    }
    if (tab.requestId.trim().length > 0) {
      query.set("request_id", tab.requestId.trim());
    }
    if (tab.search.trim().length > 0) {
      query.set("search", tab.search.trim());
    }
    if (tab.file.trim().length > 0) {
      query.set("file", tab.file.trim());
    }

    return `${this.#baseUrl}/api/v1/export?${query.toString()}`;
  }

  async #requestJson<TResponse>(
    path: string,
    init: RequestInit,
    signal?: AbortSignal,
  ): Promise<TResponse> {
    const url = `${this.#baseUrl}${path}`;
    const requestInit: RequestInit =
      signal === undefined ? { ...init, cache: "no-store" } : { ...init, cache: "no-store", signal };

    const response = await this.#fetch(url, requestInit);

    if (!response.ok) {
      const errorMessage = await ApiClient.#extractErrorMessage(response);
      throw new ApiError(path, response.status, errorMessage);
    }

    return (await response.json()) as TResponse;
  }

  static async #extractErrorMessage(response: Response): Promise<string> {
    try {
      const text = await response.text();
      if (text.trim().length === 0) {
        return `HTTP ${response.status} ${response.statusText}`.trim();
      }

      try {
        const parsed = JSON.parse(text) as ErrorEnvelope;
        if (typeof parsed.error === "string" && parsed.error.trim().length > 0) {
          return parsed.error;
        }
      } catch {
        // Not JSON; return plain body snippet
      }

      return text.slice(0, 200);
    } catch {
      return `HTTP ${response.status}`;
    }
  }
}
