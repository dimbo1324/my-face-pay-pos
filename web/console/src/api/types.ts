export type LogCategory =
  | "services"
  | "docker"
  | "admin"
  | "android"
  | "xtask"
  | "stand"
  | "tests"
  | "reports";

export type Severity = "TRACE" | "DEBUG" | "INFO" | "WARN" | "ERROR";

export interface LogLevelView {
  local: string;
  docker: string;
  local_source: string;
  docker_source: string;
}

export interface CategoryCountView {
  category: string;
  file_count: number;
  entry_count: number;
}

export interface ServiceCountView {
  service: string;
  entry_count: number;
  error_count: number;
  warn_count: number;
  status: string;
}

export interface ParserDescriptor {
  format_id: string;
  description: string;
}

export interface StatusResponse {
  enabled: boolean;
  log_level: LogLevelView;
  out_directory: string;
  categories: CategoryCountView[];
  services: ServiceCountView[];
  active_traces_count: number;
  error_count: number;
  warn_count: number;
  total_entries: number;
  parsers: ParserDescriptor[];
}

export interface ToggleResponse {
  enabled: boolean;
}

export interface LogEntry {
  id: number;
  timestamp: string;
  level: string;
  category: LogCategory;
  service: string;
  node: string;
  target: string;
  message: string;
  request_id: string | null;
  span: string | null;
  duration_ms: number | null;
  decision: string | null;
  outcome: string | null;
  file_path: string;
  line_number: number;
  format_id: string;
  simulated: boolean;
  fields: Record<string, string>;
}

export interface LogQuery {
  category?: string;
  service?: string;
  level?: string;
  request_id?: string;
  search?: string;
  file?: string;
  limit?: number;
  after_id?: number;
  format?: "json" | "jsonl" | "csv" | "text";
}

export interface QueryStats {
  error_count: number;
  warn_count: number;
  info_count: number;
  debug_count: number;
}

export interface LogQueryResponse {
  enabled: boolean;
  entries: LogEntry[];
  total_matched: number;
  latest_id: number;
  stats: QueryStats;
}

export interface StreamEvent {
  kind: string;
  latest_id: number;
  new_entries: LogEntry[];
  traces_count: number;
}

export interface TraceHop {
  node: string;
  service: string;
  operation: string;
  started_at: string;
  duration_ms: number | null;
  status: string;
  summary: string;
  details: Record<string, string>;
}

export interface TraceEdge {
  from: string;
  to: string;
  protocol: string;
  status: string;
  latency_ms: number | null;
}

export interface ProcessTrace {
  request_id: string;
  flow_kind: string;
  started_at: string;
  updated_at: string;
  total_duration_ms: number;
  status: string;
  outcome: string | null;
  current_node: string;
  hops: TraceHop[];
  edges: TraceEdge[];
}

export interface TopologyNodeView {
  id: string;
  label: string;
  role: string;
  status: string;
  requests_processed: number;
  avg_latency_ms: number;
  p90_latency_ms: number;
  error_count: number;
  warn_count: number;
  last_seen_at: string | null;
}

export interface TopologyLinkView {
  from: string;
  to: string;
  protocol: string;
  active_count: number;
  total_count: number;
  error_count: number;
  last_latency_ms: number | null;
}

export interface TopologyGraph {
  nodes: TopologyNodeView[];
  links: TopologyLinkView[];
}

export interface TracesResponse {
  enabled: boolean;
  traces: ProcessTrace[];
  topology: TopologyGraph;
}

export interface TraceDetailResponse {
  trace: ProcessTrace;
  entries: LogEntry[];
}

export interface DiscoveredFile {
  relative_path: string;
  category: LogCategory;
  service: string;
  size_bytes: number;
  modified_at: string;
  line_count: number;
}

export interface FilesResponse {
  files: DiscoveredFile[];
}

export type SimulationScenario =
  | "happy_payment"
  | "spoof_blocked"
  | "enrollment"
  | "bank_decline"
  | "clear";

export interface SimulateResponse {
  scenario: string;
  request_id: string;
  entries_generated: number;
}

export interface CapabilitiesModules {
  overview: boolean;
  logs: boolean;
  pipeline: boolean;
  fleet: boolean;
  cli: boolean;
  pty: boolean;
}

export interface CapabilitiesCli {
  enabled: boolean;
  wsPath: string;
  schemaPath: string;
}

export interface CapabilitiesHealth {
  servicesPath: string;
  alertsPath: string;
  fleetPath: string;
}

export interface CapabilitiesResponse {
  mode: "local" | "remote";
  hostOs: string;
  bindAddress: string;
  operatorId: string;
  maxCmdBytes: number;
  modules: CapabilitiesModules;
  cli: CapabilitiesCli;
  health: CapabilitiesHealth;
}

export interface CliOptionSchema {
  name: string;
  short?: string;
  valueHint?: string;
  required?: boolean;
  description: string;
}

export interface CliCommandSchema {
  path: string[];
  summary: string;
  description?: string;
  destructive?: boolean;
  requiresReason?: boolean;
  supportsDryRun?: boolean;
  options: CliOptionSchema[];
  examples?: string[];
}

export interface CliSchema {
  version: string;
  binary: string;
  commands: CliCommandSchema[];
}

export type CliWsClientMsg =
  | { type: "exec"; id: string; argv: string[]; dryRun?: boolean }
  | { type: "confirm"; id: string; token: string; targetShortId: string }
  | { type: "cancel"; id: string }
  | { type: "ping"; ts: number };

export type CliWsServerMsg =
  | { type: "ready"; operatorId: string; mode: "local" | "remote" }
  | { type: "stdout"; id: string; chunk: string }
  | { type: "stderr"; id: string; chunk: string }
  | {
      type: "confirm_required";
      id: string;
      token: string;
      expiresAtMs: number;
      targetShortId: string;
      summary: string;
      reason: string;
    }
  | { type: "exit"; id: string; code: number; durationMs: number }
  | { type: "error"; id?: string; code: string; message: string }
  | { type: "pong"; ts: number };

export interface ServiceHealthEntry {
  id: string;
  name: string;
  status: "healthy" | "degraded" | "down" | "unknown";
  latencyMs: number | null;
  uptimeSecs: number | null;
  version: string | null;
  checkedAt: string;
  endpoint?: string;
  message?: string;
}

export interface HealthSummary {
  total: number;
  healthy: number;
  degraded: number;
  down: number;
  avgLatencyMs: number;
}

export interface HealthServicesResponse {
  checkedAt: string;
  summary: HealthSummary;
  services: ServiceHealthEntry[];
}

export interface AlertItem {
  id: string;
  severity: "critical" | "warning" | "info";
  source: string;
  title: string;
  message: string;
  createdAt: string;
  acknowledged?: boolean;
  requestId?: string;
}

export interface AlertsResponse {
  generatedAt: string;
  total: number;
  alerts: AlertItem[];
}

export interface FleetTerminalEntry {
  terminalId: string;
  label: string;
  merchantId?: string;
  status: "online" | "degraded" | "offline" | "revoked";
  appVersion?: string;
  osVersion?: string;
  ipAddress?: string;
  lastSeenAt: string;
  activeSession?: boolean;
  errorRatePct?: number;
  avgLatencyMs?: number;
  certExpiresAt?: string;
}

export interface FleetTerminalsResponse {
  updatedAt: string;
  total: number;
  online: number;
  degraded: number;
  offline: number;
  revoked: number;
  terminals: FleetTerminalEntry[];
}
