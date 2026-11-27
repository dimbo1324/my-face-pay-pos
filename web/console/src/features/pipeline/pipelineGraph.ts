import type { ProcessTrace, TopologyGraph, TopologyNodeView } from "@/api/types";

export const NODE_WIDTH = 216;
export const COLUMN_GAP = 84;
export const ROW_GAP = 92;
export const NODE_HEIGHT = 104;

export type HandleId = "in-left" | "in-top" | "in-right" | "out-right" | "out-bottom" | "out-left";

export interface GridCell {
  column: number;
  row: number;
}

export interface PipelineNodeSpec {
  id: string;
  label: string;
  role: string;
  cell: GridCell;
}

export interface PipelineLinkSpec {
  source: string;
  target: string;
  protocol: string;
}

export interface PipelineNodeModel {
  id: string;
  label: string;
  role: string;
  status: string;
  requests: number;
  avgMs: number;
  p90Ms: number;
  errors: number;
  warns: number;
  position: { x: number; y: number };
}

export interface PipelineEdgeModel {
  id: string;
  source: string;
  target: string;
  sourceHandle: HandleId;
  targetHandle: HandleId;
  label: string;
  fullLabel: string;
  inTrace: boolean;
}

export const PIPELINE_NODES: ReadonlyArray<PipelineNodeSpec> = [
  {
    id: "android-pos",
    label: "Android POS",
    role: "CameraX, BestShot, liveness",
    cell: { column: 0, row: 0 },
  },
  { id: "gateway", label: "Gateway", role: "REST mTLS, anti-replay", cell: { column: 1, row: 0 } },
  {
    id: "nats",
    label: "NATS JetStream",
    role: "Protobuf request/reply",
    cell: { column: 2, row: 0 },
  },
  {
    id: "biometric-worker",
    label: "Biometric Worker",
    role: "ONNX liveness & embedding",
    cell: { column: 3, row: 0 },
  },
  {
    id: "identity-service",
    label: "Identity Service",
    role: "Enrollment, 1:N decision",
    cell: { column: 3, row: 1 },
  },
  { id: "qdrant", label: "Qdrant", role: "Vector search", cell: { column: 4, row: 1 } },
  {
    id: "payment-adapter",
    label: "Payment Adapter",
    role: "Sale, void, simulator",
    cell: { column: 2, row: 1 },
  },
  {
    id: "audit-service",
    label: "Audit Service",
    role: "Hash-chained trail",
    cell: { column: 1, row: 1 },
  },
  {
    id: "postgres",
    label: "PostgreSQL",
    role: "Users, terminals, ledger",
    cell: { column: 3, row: 2 },
  },
];

export const PIPELINE_LINKS: ReadonlyArray<PipelineLinkSpec> = [
  { source: "android-pos", target: "gateway", protocol: "HTTPS mTLS" },
  { source: "gateway", target: "nats", protocol: "NATS JetStream" },
  { source: "nats", target: "biometric-worker", protocol: "NATS Protobuf" },
  { source: "biometric-worker", target: "identity-service", protocol: "NATS Protobuf" },
  { source: "identity-service", target: "qdrant", protocol: "gRPC/HTTP Vector" },
  { source: "identity-service", target: "postgres", protocol: "SQL TLS" },
  { source: "identity-service", target: "payment-adapter", protocol: "NATS Protobuf" },
  { source: "payment-adapter", target: "postgres", protocol: "SQL TLS" },
  { source: "payment-adapter", target: "audit-service", protocol: "NATS JetStream" },
];

const SHORT_PROTOCOLS: ReadonlyArray<[RegExp, string]> = [
  [/mtls/i, "mTLS"],
  [/jetstream/i, "JetStream"],
  [/protobuf/i, "Protobuf"],
  [/vector/i, "Vector"],
  [/sql/i, "SQL"],
  [/grpc/i, "gRPC"],
  [/https?/i, "HTTPS"],
];

export const MAX_EDGE_LABEL_LENGTH = 10;

export function shortProtocolLabel(protocol: string): string {
  for (const [pattern, label] of SHORT_PROTOCOLS) {
    if (pattern.test(protocol)) return label;
  }
  const words = protocol.trim().split(/\s+/).filter(Boolean);
  const last = words[words.length - 1] ?? "";
  return last.slice(0, MAX_EDGE_LABEL_LENGTH);
}

export function cellPosition(cell: GridCell): { x: number; y: number } {
  return {
    x: cell.column * (NODE_WIDTH + COLUMN_GAP),
    y: cell.row * (NODE_HEIGHT + ROW_GAP),
  };
}

export function pickHandles(
  source: GridCell,
  target: GridCell,
): { sourceHandle: HandleId; targetHandle: HandleId } {
  if (source.row === target.row) {
    return target.column >= source.column
      ? { sourceHandle: "out-right", targetHandle: "in-left" }
      : { sourceHandle: "out-left", targetHandle: "in-right" };
  }
  if (source.column === target.column) {
    return { sourceHandle: "out-bottom", targetHandle: "in-top" };
  }
  return target.column > source.column
    ? { sourceHandle: "out-bottom", targetHandle: "in-left" }
    : { sourceHandle: "out-bottom", targetHandle: "in-right" };
}

export function traceNodeIds(trace: ProcessTrace | null): Set<string> {
  const ids = new Set<string>();
  if (!trace) return ids;
  for (const hop of trace.hops) {
    ids.add(hop.node);
    ids.add(hop.service);
  }
  return ids;
}

export function buildPipelineNodes(topology: TopologyGraph | null): PipelineNodeModel[] {
  const live = new Map<string, TopologyNodeView>();
  for (const node of topology?.nodes ?? []) {
    live.set(node.id, node);
  }
  return PIPELINE_NODES.map((spec) => {
    const view = live.get(spec.id);
    return {
      id: spec.id,
      label: view?.label ?? spec.label,
      role: view?.role ?? spec.role,
      status: view?.status ?? "idle",
      requests: view?.requests_processed ?? 0,
      avgMs: view?.avg_latency_ms ?? 0,
      p90Ms: view?.p90_latency_ms ?? 0,
      errors: view?.error_count ?? 0,
      warns: view?.warn_count ?? 0,
      position: cellPosition(spec.cell),
    };
  });
}

export function pipelineLinks(topology: TopologyGraph | null): PipelineLinkSpec[] {
  const known = new Set(PIPELINE_NODES.map((node) => node.id));
  const fromTopology = (topology?.links ?? [])
    .filter((link) => known.has(link.from) && known.has(link.to) && link.from !== link.to)
    .map((link) => ({ source: link.from, target: link.to, protocol: link.protocol }));
  if (fromTopology.length === 0) return [...PIPELINE_LINKS];

  const seen = new Set<string>();
  return fromTopology.filter((link) => {
    const key = `${link.source}->${link.target}`;
    if (seen.has(key)) return false;
    seen.add(key);
    return true;
  });
}

export function buildPipelineEdges(
  topology: TopologyGraph | null,
  activeTrace: ProcessTrace | null,
): PipelineEdgeModel[] {
  const cells = new Map(PIPELINE_NODES.map((node) => [node.id, node.cell]));
  const traceEdges = new Set((activeTrace?.edges ?? []).map((e) => `${e.from}->${e.to}`));
  const traceNodes = traceNodeIds(activeTrace);

  return pipelineLinks(topology).flatMap((link) => {
    const sourceCell = cells.get(link.source);
    const targetCell = cells.get(link.target);
    if (!sourceCell || !targetCell) return [];
    const key = `${link.source}->${link.target}`;
    return [
      {
        id: `e-${link.source}-${link.target}`,
        source: link.source,
        target: link.target,
        ...pickHandles(sourceCell, targetCell),
        label: shortProtocolLabel(link.protocol),
        fullLabel: link.protocol,
        inTrace:
          traceEdges.has(key) || (traceNodes.has(link.source) && traceNodes.has(link.target)),
      },
    ];
  });
}

export function activeHopNode(trace: ProcessTrace | null, hopIndex: number): string {
  if (!trace || hopIndex < 0) return "";
  const hop = trace.hops[hopIndex];
  return hop ? hop.node || hop.service : "";
}

export function nextHopIndex(current: number, hopCount: number): number {
  if (hopCount <= 0) return -1;
  return (current + 1) % hopCount;
}

export function nodeStatusColor(status: string): string {
  const s = status.toLowerCase();
  if (s === "healthy" || s === "ok" || s === "active") return "var(--status-success)";
  if (s === "warning" || s === "warn" || s === "degraded") return "var(--status-warning)";
  if (s === "error" || s === "down" || s === "failed") return "var(--status-danger)";
  return "var(--fg-muted)";
}
