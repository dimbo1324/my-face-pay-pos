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

export const API_ROUTES = {
  status: "/api/v1/status",
  logs: "/api/v1/logs",
  traces: "/api/v1/traces",
  files: "/api/v1/files",
  logLevel: "/api/v1/log-level",
  toggle: "/api/v1/toggle",
  simulate: "/api/v1/simulate",
  simulateClear: "/api/v1/simulate/clear",
  export: "/api/v1/export",
  stream: "/api/v1/stream",
} as const;

const JSON_HEADERS: Readonly<Record<string, string>> = {
  "Content-Type": "application/json",
};

const MAX_ERROR_BODY_LENGTH = 200;

interface FilterQueryInput {
  readonly category?: LogQueryParams["category"];
  readonly service?: string;
  readonly level?: LogQueryParams["level"];
  readonly requestId?: string;
  readonly search?: string;
  readonly file?: string;
}

function appendLogFilterParams(query: URLSearchParams, params: FilterQueryInput): void {
  if (params.category !== undefined && params.category !== "all") {
    query.set("category", params.category);
  }

  const trimmedService = params.service?.trim() ?? "";
  if (trimmedService.length > 0 && trimmedService.toLowerCase() !== "all") {
    query.set("service", trimmedService);
  }

  if (params.level !== undefined && params.level !== "ALL") {
    query.set("level", params.level);
  }

  const trimmedRequestId = params.requestId?.trim() ?? "";
  if (trimmedRequestId.length > 0) {
    query.set("request_id", trimmedRequestId);
  }

  const trimmedSearch = params.search?.trim() ?? "";
  if (trimmedSearch.length > 0) {
    query.set("search", trimmedSearch);
  }

  const trimmedFile = params.file?.trim() ?? "";
  if (trimmedFile.length > 0) {
    query.set("file", trimmedFile);
  }
}

export class ApiClient {
  readonly #baseUrl: string;
  readonly #fetch: FetchLike;

  public constructor(baseUrl = "", fetchImpl?: FetchLike) {
    this.#baseUrl = baseUrl.replace(/\/+$/, "");
    this.#fetch = fetchImpl ?? ((input, init) => globalThis.fetch(input, init));
  }

  public getStatus(signal?: AbortSignal): Promise<StatusResponse> {
    return this.#requestJson<StatusResponse>(API_ROUTES.status, { method: "GET" }, signal);
  }

  public getLogs(params?: LogQueryParams, signal?: AbortSignal): Promise<LogQueryResponse> {
    const query = new URLSearchParams();

    if (params !== undefined) {
      appendLogFilterParams(query, params);
      if (params.limit !== undefined && params.limit > 0) {
        query.set("limit", String(Math.floor(params.limit)));
      }
      if (params.afterId !== undefined && params.afterId > 0) {
        query.set("after_id", String(Math.floor(params.afterId)));
      }
    }

    const suffix = query.toString();
    const path = suffix.length > 0 ? `${API_ROUTES.logs}?${suffix}` : API_ROUTES.logs;
    return this.#requestJson<LogQueryResponse>(path, { method: "GET" }, signal);
  }

  public getTraces(signal?: AbortSignal): Promise<TracesResponse> {
    return this.#requestJson<TracesResponse>(API_ROUTES.traces, { method: "GET" }, signal);
  }

  public getTraceDetail(requestId: string, signal?: AbortSignal): Promise<TraceDetailResponse> {
    const encoded = encodeURIComponent(requestId);
    return this.#requestJson<TraceDetailResponse>(
      `${API_ROUTES.traces}/${encoded}`,
      { method: "GET" },
      signal,
    );
  }

  public getFiles(signal?: AbortSignal): Promise<FilesResponse> {
    return this.#requestJson<FilesResponse>(API_ROUTES.files, { method: "GET" }, signal);
  }

  public getLogLevel(signal?: AbortSignal): Promise<LogLevelView> {
    return this.#requestJson<LogLevelView>(API_ROUTES.logLevel, { method: "GET" }, signal);
  }

  public setLogLevel(
    level: LogLevelName,
    scope: LogLevelScope = "both",
    signal?: AbortSignal,
  ): Promise<LogLevelView> {
    return this.#requestJson<LogLevelView>(
      API_ROUTES.logLevel,
      {
        method: "POST",
        headers: JSON_HEADERS,
        body: JSON.stringify({ level, scope }),
      },
      signal,
    );
  }

  public setRuntimeEnabled(enabled: boolean, signal?: AbortSignal): Promise<ToggleResponse> {
    return this.#requestJson<ToggleResponse>(
      API_ROUTES.toggle,
      {
        method: "POST",
        headers: JSON_HEADERS,
        body: JSON.stringify({ enabled }),
      },
      signal,
    );
  }

  public simulate(scenario: SimulationScenario, signal?: AbortSignal): Promise<SimulateResponse> {
    return this.#requestJson<SimulateResponse>(
      API_ROUTES.simulate,
      {
        method: "POST",
        headers: JSON_HEADERS,
        body: JSON.stringify({ scenario }),
      },
      signal,
    );
  }

  public clearSimulation(signal?: AbortSignal): Promise<SimulateResponse> {
    return this.#requestJson<SimulateResponse>(
      API_ROUTES.simulateClear,
      {
        method: "POST",
        headers: JSON_HEADERS,
      },
      signal,
    );
  }

  public buildExportUrl(format: ExportFormat, tab: TerminalTabState): string {
    const query = new URLSearchParams();
    query.set("format", format);
    appendLogFilterParams(query, tab);

    return `${this.#baseUrl}${API_ROUTES.export}?${query.toString()}`;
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

      return text.slice(0, MAX_ERROR_BODY_LENGTH);
    } catch {
      return `HTTP ${response.status}`;
    }
  }
}
