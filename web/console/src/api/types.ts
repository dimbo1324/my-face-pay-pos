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
  min_level?: string;
  request_id?: string;
  search?: string;
  file?: string;
  limit?: number;
  after_id?: number;
  format?: "json" | "jsonl" | "csv" | "text" | "log";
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
  logs: boolean;
  traces: boolean;
  simulation: boolean;
  domainCli: boolean;
  pty: boolean;
  fleet: boolean;
  health: boolean;
}

export interface CapabilitiesCli {
  wsPath: string;
  schemaPath: string;
  adminApiConfigured: boolean;
  defaultTenantId: string | null;
  allowSkipConfirm: boolean;
}

export interface CapabilitiesHealth {
  prometheusConfigured: boolean;
  grafanaUrl: string;
  targetsCount: number;
  /** Additive: probe latency (ms) above which a ready service is reported `degraded`. */
  degradedLatencyMs?: number;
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

export interface CliPositionalSchema {
  name: string;
  valueName: string;
  required: boolean;
  help: string;
  possibleValues: string[];
}

export interface CliOptionSchema {
  id: string;
  long: string | null;
  short: string | null;
  takesValue: boolean;
  valueName: string | null;
  env: string | null;
  defaultValues: string[];
  help: string;
  possibleValues: string[];
  required: boolean;
  repeatable: boolean;
  webBlocked: boolean;
}

export interface CliMutationMeta {
  requiresReason: boolean;
  supportsDryRun: boolean;
  irreversible: boolean;
  confirmKind: "confirm" | "short_target";
}

/** `remote_mtls` needs the gateway admin API; `hybrid` runs locally or remotely. */
export type CliExecutionMode = "local" | "health_probe" | "hybrid" | "remote_mtls";

export interface CliCommandSchema {
  path: string[];
  actionId: string;
  group: string;
  about: string;
  usage: string;
  positionals: CliPositionalSchema[];
  options: CliOptionSchema[];
  executionMode: CliExecutionMode;
  gatewayImplemented: boolean;
  risk: "read" | "mut" | "confirm";
  mutation: CliMutationMeta | null;
  webAllowed: boolean;
  webBlockedFlags: string[];
}

export interface CliSchema {
  binary: string;
  version: string;
  adminApiConfigured: boolean;
  globalOptions: CliOptionSchema[];
  commands: CliCommandSchema[];
}

export type CliWsClientMsg =
  | { type: "exec"; execId: string; line: string; dryRun?: boolean }
  | { type: "confirm"; execId: string; token: string; answer: string }
  | { type: "cancel"; execId: string };

export type CliWsServerMsg =
  | { type: "started"; execId: string; line?: string; dryRun?: boolean }
  | { type: "chunk"; execId: string; stream: "stdout" | "stderr"; data: string }
  | {
      type: "prompt";
      execId: string;
      token: string;
      kind: "short_target" | "confirm";
      expectedPrefix: string;
      target: string;
      action: string;
      reason: string;
      irreversible: boolean;
      timeoutSecs: number;
      message: string;
    }
  | { type: "exit"; execId: string; code: number; durationMs: number; error: string | null };

export interface HealthProbeOutcome {
  ok: boolean;
  statusCode: number | null;
  service: string | null;
  version: string | null;
  detail: string | null;
}

export interface ServiceHealthEntry {
  name: string;
  baseUrl: string;
  healthy: boolean;
  live: HealthProbeOutcome;
  ready: HealthProbeOutcome;
  latencyMs: number;
  version: string | null;
  metricsReachable: boolean;
  metricsCount: number;
  /** Additive: `degraded` = live and ready, but slower than `degradedThresholdMs`. */
  status?: "ok" | "degraded" | "down";
}

export interface HealthSummary {
  servicesUp: number;
  /** Additive: services counted in `servicesUp` that are `degraded`. */
  servicesDegraded?: number;
  servicesTotal: number;
  identificationsTotal: number;
  matchRatePct: number | null;
  paymentsTotal: number;
  paymentsApproved: number;
  paymentsDeclined: number;
  paymentsUnknown: number;
  paymentsStuck: number;
  livenessRefusals: number;
  auditOutboxPending: number;
  workerQueueDepth: number;
  gatewayP90Ms: number | null;
}

export interface HealthServicesResponse {
  checkedAt: string;
  /** Additive: probe latency above which a ready service is reported `degraded`. */
  degradedThresholdMs?: number;
  summary: HealthSummary;
  services: ServiceHealthEntry[];
}

export interface PrometheusAlert {
  labels: Record<string, unknown> | null;
  annotations: Record<string, unknown> | null;
  state: string;
  activeAt: string | null;
  value: string | null;
}

export interface AlertsResponse {
  prometheusConfigured: boolean;
  prometheusConnected: boolean;
  grafanaUrl: string;
  alerts: PrometheusAlert[];
}

export type FleetTerminalStatus = "active" | "blocked" | "revoked" | "observed";

export interface FleetTerminalEntry {
  id: string;
  tenantId: string | null;
  name: string;
  certificateFingerprint: string | null;
  status: string;
  canEnroll: boolean | null;
  createdAt: string | null;
  source: "admin_api" | "logs_inferred";
  lastSeenAt: string | null;
  requestsCount: number;
  errorCount: number;
  avgLatencyMs: number | null;
}

export interface FleetTerminalsResponse {
  adminApiConfigured: boolean;
  tenantId: string | null;
  error: string | null;
  terminals: FleetTerminalEntry[];
}
