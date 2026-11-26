export type LogCategory =
  | "services"
  | "docker"
  | "android"
  | "admin"
  | "xtask"
  | "stand"
  | "tests"
  | "reports";

export const LOG_CATEGORIES: readonly LogCategory[] = [
  "services",
  "docker",
  "android",
  "admin",
  "xtask",
  "stand",
  "tests",
  "reports",
] as const;

export type CategoryFilter = "all" | LogCategory;

export type Severity = "TRACE" | "DEBUG" | "INFO" | "WARN" | "ERROR";

export const SEVERITY_LEVELS: readonly Severity[] = [
  "TRACE",
  "DEBUG",
  "INFO",
  "WARN",
  "ERROR",
] as const;

export type SeverityFilter = "ALL" | Severity;

export type PipelineNodeId =
  | "android-pos"
  | "gateway"
  | "nats"
  | "biometric-worker"
  | "identity-service"
  | "storage"
  | "payment-adapter"
  | "audit-service";

export type LogLevelName = "off" | "important" | "all";

export type LogLevelScope = "local" | "docker" | "both";

export type SimulationScenario =
  | "happy_payment"
  | "spoof_blocked"
  | "enrollment"
  | "bank_decline"
  | "clear";

export type ExportFormat = "jsonl" | "json" | "csv" | "log";

export type ThemeMode = "dark" | "light";

export type ViewId =
  | "overview"
  | "services"
  | "pipeline"
  | "terminal"
  | "traces"
  | "files"
  | "settings";

export type ConnectionState = "live" | "polling" | "paused" | "offline";

export type NodeHealthStatus = "idle" | "ok" | "warn" | "error";

export interface LogEntry {
  readonly id: number;
  readonly timestamp: string;
  readonly level: string;
  readonly category: LogCategory;
  readonly service: string;
  readonly node: string;
  readonly target: string;
  readonly message: string;
  readonly request_id: string | null;
  readonly span: string | null;
  readonly duration_ms: number | null;
  readonly decision: string | null;
  readonly outcome: string | null;
  readonly file_path: string;
  readonly line_number: number;
  readonly format_id: string;
  readonly simulated: boolean;
  readonly fields: Readonly<Record<string, string>>;
}

export interface TraceHop {
  readonly node: string;
  readonly service: string;
  readonly operation: string;
  readonly started_at: string;
  readonly duration_ms: number | null;
  readonly status: string;
  readonly summary: string;
  readonly details: Readonly<Record<string, string>>;
}

export interface TraceEdge {
  readonly from: string;
  readonly to: string;
  readonly protocol: string;
  readonly status: string;
  readonly latency_ms: number | null;
}

export interface ProcessTrace {
  readonly request_id: string;
  readonly flow_kind: string;
  readonly started_at: string;
  readonly updated_at: string;
  readonly total_duration_ms: number;
  readonly status: string;
  readonly outcome: string | null;
  readonly current_node: string;
  readonly hops: readonly TraceHop[];
  readonly edges: readonly TraceEdge[];
}

export interface TopologyNodeView {
  readonly id: string;
  readonly label: string;
  readonly role: string;
  readonly status: string;
  readonly requests_processed: number;
  readonly avg_latency_ms: number;
  readonly p90_latency_ms: number;
  readonly error_count: number;
  readonly warn_count: number;
  readonly last_seen_at: string | null;
}

export interface TopologyLinkView {
  readonly from: string;
  readonly to: string;
  readonly protocol: string;
  readonly active_count: number;
  readonly total_count: number;
  readonly error_count: number;
  readonly last_latency_ms: number | null;
}

export interface TopologyGraph {
  readonly nodes: readonly TopologyNodeView[];
  readonly links: readonly TopologyLinkView[];
}

export interface DiscoveredFile {
  readonly relative_path: string;
  readonly category: LogCategory;
  readonly service: string;
  readonly size_bytes: number;
  readonly modified_at: string;
  readonly line_count: number;
}

export interface CategoryCountView {
  readonly category: string;
  readonly file_count: number;
  readonly entry_count: number;
}

export interface ServiceCountView {
  readonly service: string;
  readonly entry_count: number;
  readonly error_count: number;
  readonly warn_count: number;
  readonly status: string;
}

export interface ParserDescriptor {
  readonly format_id: string;
  readonly description: string;
}

export interface LogLevelView {
  readonly local: string;
  readonly docker: string;
  readonly local_source: string;
  readonly docker_source: string;
}

export interface QueryStats {
  readonly error_count: number;
  readonly warn_count: number;
  readonly info_count: number;
  readonly debug_count: number;
}

export interface StatusResponse {
  readonly enabled: boolean;
  readonly log_level: LogLevelView;
  readonly out_directory: string;
  readonly categories: readonly CategoryCountView[];
  readonly services: readonly ServiceCountView[];
  readonly active_traces_count: number;
  readonly error_count: number;
  readonly warn_count: number;
  readonly total_entries: number;
  readonly parsers: readonly ParserDescriptor[];
}

export interface LogQueryResponse {
  readonly enabled: boolean;
  readonly entries: readonly LogEntry[];
  readonly total_matched: number;
  readonly latest_id: number;
  readonly stats: QueryStats;
}

export interface TracesResponse {
  readonly enabled: boolean;
  readonly traces: readonly ProcessTrace[];
  readonly topology: TopologyGraph;
}

export interface TraceDetailResponse {
  readonly trace: ProcessTrace;
  readonly entries: readonly LogEntry[];
}

export interface FilesResponse {
  readonly files: readonly DiscoveredFile[];
}

export interface SimulateResponse {
  readonly scenario: string;
  readonly request_id: string;
  readonly entries_generated: number;
}

export interface ToggleResponse {
  readonly enabled: boolean;
}

export interface StreamEventPayload {
  readonly kind: string;
  readonly latest_id: number;
  readonly new_entries: readonly LogEntry[];
  readonly traces_count: number;
}

export interface LogQueryParams {
  readonly category?: CategoryFilter;
  readonly service?: string;
  readonly level?: SeverityFilter;
  readonly requestId?: string;
  readonly search?: string;
  readonly file?: string;
  readonly limit?: number;
  readonly afterId?: number;
}

export interface TerminalTabState {
  readonly id: string;
  readonly title: string;
  readonly category: CategoryFilter;
  readonly service: string;
  readonly level: SeverityFilter;
  readonly search: string;
  readonly requestId: string;
  readonly file: string;
  readonly paused: boolean;
  readonly autoScroll: boolean;
  readonly bookmarksOnly: boolean;
  readonly bufferedCount: number;
}

export interface NodeRuntimeMetrics {
  readonly count: number;
  readonly errorCount: number;
  readonly warnCount: number;
  readonly lastLatencyMs: number | null;
  readonly status: NodeHealthStatus;
  readonly lastSeenAt: string | null;
}
