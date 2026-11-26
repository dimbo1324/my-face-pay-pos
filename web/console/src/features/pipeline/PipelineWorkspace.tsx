import {
  Background,
  Controls,
  type Edge,
  Handle,
  MarkerType,
  type Node,
  type NodeProps,
  Position,
  ReactFlow,
} from "@xyflow/react";
import "@xyflow/react/dist/style.css";
import { GitBranch, Play, Square, Trash2 } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { toast } from "sonner";
import type { ProcessTrace, SimulationScenario, TopologyNodeView } from "@/api/types";
import { useI18n } from "@/i18n/useI18n";
import { cn } from "@/shared/lib/cn";
import { useConsoleStore } from "@/store/useConsoleStore";

interface PipelineNodeData extends Record<string, unknown> {
  nodeId: string;
  label: string;
  role: string;
  status: string;
  requests: number;
  avgMs: number;
  p90Ms: number;
  errors: number;
  warns: number;
  activePulse: boolean;
  onSelect: (service: string) => void;
}

type PipelineNode = Node<PipelineNodeData, "pipelineNode">;

interface StaticNodeSpec {
  id: string;
  label: string;
  role: string;
  x: number;
  y: number;
}

const STATIC_NODES: ReadonlyArray<StaticNodeSpec> = [
  { id: "android-pos", label: "android-pos", role: "Terminal / CameraX", x: 30, y: 40 },
  { id: "gateway", label: "gateway", role: "HTTPS REST + mTLS", x: 265, y: 40 },
  { id: "nats", label: "nats", role: "JetStream Bus", x: 500, y: 40 },
  { id: "biometric-worker", label: "biometric-worker", role: "ONNX Embedding", x: 735, y: 40 },
  { id: "identity-service", label: "identity-service", role: "1:N Match Engine", x: 970, y: 40 },
  { id: "qdrant", label: "qdrant", role: "Vector Store", x: 970, y: 225 },
  { id: "postgres", label: "postgres", role: "Relational Store", x: 700, y: 225 },
  { id: "payment-adapter", label: "payment-adapter", role: "Sale / Void / ISO", x: 430, y: 225 },
  { id: "audit-service", label: "audit-service", role: "Hash-Chained Audit", x: 160, y: 225 },
];

const STATIC_EDGES: ReadonlyArray<{
  id: string;
  source: string;
  target: string;
  label: string;
}> = [
  { id: "e-pos-gw", source: "android-pos", target: "gateway", label: "HTTPS mTLS" },
  { id: "e-gw-nats", source: "gateway", target: "nats", label: "Protobuf" },
  { id: "e-nats-bio", source: "nats", target: "biometric-worker", label: "Extract" },
  { id: "e-bio-id", source: "biometric-worker", target: "identity-service", label: "128-d Vec" },
  { id: "e-id-qdrant", source: "identity-service", target: "qdrant", label: "1:N Match" },
  { id: "e-id-pg", source: "identity-service", target: "postgres", label: "SQL" },
  { id: "e-nats-pay", source: "nats", target: "payment-adapter", label: "Sale / Void" },
  { id: "e-pay-audit", source: "payment-adapter", target: "audit-service", label: "SHA-256" },
];

function nodeStatusColor(status: string): string {
  const s = status.toLowerCase();
  if (s === "healthy" || s === "ok" || s === "active") return "var(--status-success)";
  if (s === "warning" || s === "warn" || s === "degraded") return "var(--status-warning)";
  if (s === "error" || s === "down" || s === "failed") return "var(--status-danger)";
  return "var(--fg-muted)";
}

function PipelineGlassNode({ data }: NodeProps<PipelineNode>) {
  const dot = nodeStatusColor(data.status);

  return (
    <button
      type="button"
      onClick={() => data.onSelect(data.nodeId)}
      className={cn(
        "relative flex w-[196px] flex-col rounded-xl border bg-[var(--bg-card)] px-3 py-2.5 text-left shadow-md backdrop-blur-md transition-all hover:border-[var(--accent-border)]",
        data.activePulse
          ? "border-[var(--accent)] ring-2 ring-[var(--accent-glow)]"
          : "border-[var(--border-default)]",
      )}
    >
      <Handle
        type="target"
        position={Position.Left}
        className="!h-2 !w-2 !border-[var(--accent)] !bg-[var(--bg-card)]"
      />
      <Handle
        type="target"
        position={Position.Top}
        id="top"
        className="!h-2 !w-2 !border-[var(--accent)] !bg-[var(--bg-card)]"
      />

      <div className="flex items-center justify-between gap-2">
        <div className="flex min-w-0 items-center gap-1.5">
          <span
            className={cn("h-2.5 w-2.5 shrink-0 rounded-full", data.activePulse && "pulse-dot")}
            style={{ backgroundColor: dot }}
          />
          <span className="truncate font-mono text-[11.5px] font-bold text-[var(--fg-primary)]">
            {data.label}
          </span>
        </div>
        <span className="font-mono text-[9.5px] text-[var(--fg-muted)]">{data.requests} req</span>
      </div>

      <span className="mt-0.5 truncate text-[10px] text-[var(--fg-secondary)]">{data.role}</span>

      <div className="mt-2 flex items-center justify-between border-t border-[var(--border-subtle)] pt-1.5 font-mono text-[9.5px]">
        <span className="text-[var(--fg-secondary)]">
          avg {Math.round(data.avgMs)}ms · p90 {Math.round(data.p90Ms)}ms
        </span>
        <span className="flex items-center gap-1">
          {data.errors > 0 && (
            <span className="rounded bg-[var(--status-danger-bg)] px-1 font-bold text-[var(--status-danger)]">
              {data.errors}E
            </span>
          )}
          {data.warns > 0 && (
            <span className="rounded bg-[var(--status-warning-bg)] px-1 font-bold text-[var(--status-warning)]">
              {data.warns}W
            </span>
          )}
        </span>
      </div>

      <Handle
        type="source"
        position={Position.Right}
        className="!h-2 !w-2 !border-[var(--accent)] !bg-[var(--bg-card)]"
      />
      <Handle
        type="source"
        position={Position.Bottom}
        id="bottom"
        className="!h-2 !w-2 !border-[var(--accent)] !bg-[var(--bg-card)]"
      />
    </button>
  );
}

const NODE_TYPES = { pipelineNode: PipelineGlassNode };

export function PipelineWorkspace() {
  const { t } = useI18n();
  const topology = useConsoleStore((s) => s.topology);
  const traces = useConsoleStore((s) => s.traces);
  const selectedTraceId = useConsoleStore((s) => s.selectedTraceId);
  const pendingReplayTraceId = useConsoleStore((s) => s.pendingReplayTraceId);

  const setSelectedTraceId = useConsoleStore((s) => s.setSelectedTraceId);
  const consumePendingReplayTraceId = useConsoleStore((s) => s.consumePendingReplayTraceId);
  const runSimulation = useConsoleStore((s) => s.runSimulation);
  const clearSimulation = useConsoleStore((s) => s.clearSimulation);
  const openServiceInLogs = useConsoleStore((s) => s.openServiceInLogs);
  const openTraceInTraces = useConsoleStore((s) => s.openTraceInTraces);

  const [scenario, setScenario] = useState<Exclude<SimulationScenario, "clear">>("happy_payment");
  const [busy, setBusy] = useState(false);
  const [animating, setAnimating] = useState(false);
  const [activeHopIdx, setActiveHopIdx] = useState(-1);

  const recentTraces = useMemo(() => [...traces].reverse().slice(0, 10), [traces]);

  const activeTrace: ProcessTrace | null = useMemo(() => {
    if (selectedTraceId) {
      const found = traces.find((tr) => tr.request_id === selectedTraceId);
      if (found) return found;
    }
    return recentTraces[0] ?? null;
  }, [recentTraces, selectedTraceId, traces]);

  // Auto-replay when pendingReplayTraceId is set from another workspace
  useEffect(() => {
    if (!pendingReplayTraceId) return;
    const reqId = consumePendingReplayTraceId();
    if (reqId) {
      setSelectedTraceId(reqId);
      setActiveHopIdx(0);
      setAnimating(true);
    }
  }, [consumePendingReplayTraceId, pendingReplayTraceId, setSelectedTraceId]);

  // Hop-by-hop animation ticker
  useEffect(() => {
    if (!animating || !activeTrace || activeTrace.hops.length === 0) {
      if (!animating) setActiveHopIdx(-1);
      return;
    }
    const timer = setInterval(() => {
      setActiveHopIdx((prev) => {
        const next = prev + 1;
        if (next >= activeTrace.hops.length) {
          return 0;
        }
        return next;
      });
    }, 850);
    return () => clearInterval(timer);
  }, [activeTrace, animating]);

  const activeHopNodeId =
    animating && activeTrace && activeHopIdx >= 0
      ? (activeTrace.hops[activeHopIdx]?.node ?? activeTrace.hops[activeHopIdx]?.service ?? "")
      : "";

  const activeTraceNodes = useMemo(() => {
    const set = new Set<string>();
    if (activeTrace) {
      for (const h of activeTrace.hops) {
        set.add(h.node);
        set.add(h.service);
      }
    }
    return set;
  }, [activeTrace]);

  const topoById = useMemo(() => {
    const map = new Map<string, TopologyNodeView>();
    for (const n of topology?.nodes ?? []) {
      map.set(n.id, n);
    }
    return map;
  }, [topology?.nodes]);

  const nodes = useMemo<PipelineNode[]>(() => {
    return STATIC_NODES.map((spec) => {
      const live = topoById.get(spec.id);
      const isPulse =
        activeHopNodeId === spec.id ||
        (animating && activeHopIdx < 0 && activeTraceNodes.has(spec.id));
      return {
        id: spec.id,
        type: "pipelineNode",
        position: { x: spec.x, y: spec.y },
        data: {
          nodeId: spec.id,
          label: live?.label ?? spec.label,
          role: live?.role ?? spec.role,
          status: live?.status ?? "idle",
          requests: live?.requests_processed ?? 0,
          avgMs: live?.avg_latency_ms ?? 0,
          p90Ms: live?.p90_latency_ms ?? 0,
          errors: live?.error_count ?? 0,
          warns: live?.warn_count ?? 0,
          activePulse: isPulse,
          onSelect: openServiceInLogs,
        },
      };
    });
  }, [activeHopIdx, activeHopNodeId, activeTraceNodes, animating, openServiceInLogs, topoById]);

  const edges = useMemo<Edge[]>(() => {
    const traceEdgeSet = new Set((activeTrace?.edges ?? []).map((e) => `${e.from}->${e.to}`));
    return STATIC_EDGES.map((edge) => {
      const isInTrace =
        traceEdgeSet.has(`${edge.source}->${edge.target}`) ||
        (activeTraceNodes.has(edge.source) && activeTraceNodes.has(edge.target));
      const highlight = animating && isInTrace;
      return {
        id: edge.id,
        source: edge.source,
        target: edge.target,
        label: edge.label,
        animated: highlight,
        markerEnd: {
          type: MarkerType.ArrowClosed,
          color: highlight ? "var(--accent)" : "var(--fg-muted)",
        },
        style: {
          stroke: highlight ? "var(--accent)" : "var(--border-strong)",
          strokeWidth: highlight ? 2.6 : 1.5,
        },
        labelStyle: {
          fill: highlight ? "var(--accent)" : "var(--fg-secondary)",
          fontSize: 10,
          fontFamily: "var(--font-term)",
          fontWeight: 600,
        },
        labelBgStyle: {
          fill: "var(--bg-surface)",
          fillOpacity: 0.9,
        },
      };
    });
  }, [activeTrace?.edges, activeTraceNodes, animating]);

  const handleRunSimulation = async () => {
    setBusy(true);
    try {
      await runSimulation(scenario);
      toast.success(`${t.toasts.simulationStarted}: ${scenario}`);
      setAnimating(true);
      setActiveHopIdx(0);
    } catch (err) {
      toast.error(
        `${t.toasts.errorPrefix}: ${err instanceof Error ? err.message : "Simulation failed"}`,
      );
    } finally {
      setBusy(false);
    }
  };

  const handleClearSim = async () => {
    setBusy(true);
    try {
      await clearSimulation();
      setAnimating(false);
      setActiveHopIdx(-1);
      toast.success(t.toasts.simulationCleared);
    } catch (err) {
      toast.error(
        `${t.toasts.errorPrefix}: ${err instanceof Error ? err.message : "Clear failed"}`,
      );
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="flex h-full min-h-0 flex-col gap-2.5 p-3.5">
      {/* Toolbar */}
      <div className="glass-panel flex flex-wrap items-center justify-between gap-2 rounded-xl px-3 py-2">
        <div className="flex flex-wrap items-center gap-2">
          <select
            aria-label="Simulation scenario"
            value={scenario}
            onChange={(e) => setScenario(e.target.value as Exclude<SimulationScenario, "clear">)}
            className="h-7 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-input)] px-2.5 font-mono text-[11.5px] text-[var(--fg-primary)] outline-none focus:border-[var(--accent-border)]"
          >
            <option value="happy_payment">happy_payment</option>
            <option value="spoof_blocked">spoof_blocked</option>
            <option value="enrollment">enrollment</option>
            <option value="bank_decline">bank_decline</option>
          </select>

          <button
            type="button"
            disabled={busy}
            onClick={() => void handleRunSimulation()}
            className="inline-flex h-7 items-center gap-1.5 rounded-lg px-2.5 text-[11.5px] font-semibold disabled:opacity-50"
            style={{ background: "var(--accent)", color: "var(--accent-on)" }}
          >
            <Play className="h-3 w-3" />
            <span>Run Simulation</span>
          </button>

          <button
            type="button"
            disabled={!activeTrace}
            onClick={() => {
              if (animating) {
                setAnimating(false);
              } else {
                setActiveHopIdx(0);
                setAnimating(true);
              }
            }}
            className={cn(
              "inline-flex h-7 items-center gap-1.5 rounded-lg border px-2.5 text-[11.5px] font-medium disabled:opacity-40",
              animating
                ? "border-[var(--status-warning-border)] bg-[var(--status-warning-bg)] text-[var(--status-warning)]"
                : "border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--fg-secondary)] hover:text-[var(--fg-primary)]",
            )}
          >
            {animating ? <Square className="h-3 w-3" /> : <Play className="h-3 w-3" />}
            <span>{animating ? "Stop" : "Animate Flow"}</span>
          </button>

          <button
            type="button"
            disabled={busy}
            onClick={() => void handleClearSim()}
            className="inline-flex h-7 items-center gap-1.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 text-[11.5px] text-[var(--fg-secondary)] hover:border-[var(--status-danger-border)] hover:text-[var(--status-danger)]"
          >
            <Trash2 className="h-3 w-3" />
            <span>Clear Simulated</span>
          </button>
        </div>

        {/* Status Legend */}
        <div className="flex items-center gap-3 font-mono text-[10.5px] text-[var(--fg-muted)]">
          {[
            { label: "Idle", color: "var(--fg-muted)" },
            { label: "Healthy", color: "var(--status-success)" },
            { label: "Warning", color: "var(--status-warning)" },
            { label: "Error", color: "var(--status-danger)" },
          ].map((item) => (
            <span key={item.label} className="inline-flex items-center gap-1.5">
              <span className="h-2 w-2 rounded-full" style={{ backgroundColor: item.color }} />
              <span>{item.label}</span>
            </span>
          ))}
        </div>
      </div>

      {/* Interactive @xyflow/react Architecture Graph */}
      <div className="relative min-h-0 flex-1 overflow-hidden rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-pane)]">
        <ReactFlow
          nodes={nodes}
          edges={edges}
          nodeTypes={NODE_TYPES}
          fitView
          fitViewOptions={{ padding: 0.16 }}
          proOptions={{ hideAttribution: true }}
          nodesDraggable={false}
          nodesConnectable={false}
        >
          <Background gap={22} size={1} color="var(--border-subtle)" />
          <Controls showInteractive={false} />
        </ReactFlow>
      </div>

      {/* Bottom Recent Flows Strip */}
      <div className="glass-panel flex items-center gap-2 rounded-xl px-3 py-2">
        <span className="shrink-0 font-mono text-[10.5px] font-semibold uppercase tracking-wider text-[var(--fg-muted)]">
          Recent Flows:
        </span>

        <div className="scroll-box flex min-w-0 flex-1 items-center gap-1.5 overflow-x-auto pb-0.5">
          {recentTraces.length === 0 ? (
            <span className="text-[11.5px] text-[var(--fg-muted)]">
              Run a simulation to visualize live trace hops across the FacePay pipeline.
            </span>
          ) : (
            recentTraces.map((tr) => {
              const selected = activeTrace?.request_id === tr.request_id;
              return (
                <button
                  key={tr.request_id}
                  type="button"
                  onClick={() => {
                    setSelectedTraceId(tr.request_id);
                    setActiveHopIdx(0);
                    setAnimating(true);
                  }}
                  className={cn(
                    "flex shrink-0 items-center gap-2 rounded-lg border px-2.5 py-1 font-mono text-[10.5px] transition-colors",
                    selected
                      ? "border-[var(--accent-border)] bg-[var(--accent-soft)] text-[var(--fg-primary)]"
                      : "border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--fg-secondary)] hover:border-[var(--border-default)]",
                  )}
                >
                  <span className="font-bold text-[var(--accent)]">
                    {tr.request_id.slice(0, 12)}
                  </span>
                  <span>{tr.flow_kind}</span>
                  <span className="text-[var(--fg-muted)]">{tr.total_duration_ms}ms</span>
                </button>
              );
            })
          )}
        </div>

        {activeTrace && (
          <button
            type="button"
            onClick={() => openTraceInTraces(activeTrace.request_id)}
            className="inline-flex h-7 shrink-0 items-center gap-1.5 rounded-lg border border-[var(--accent-border)] bg-[var(--accent-soft)] px-2.5 text-[11px] font-semibold text-[var(--accent)]"
          >
            <GitBranch className="h-3.5 w-3.5" />
            <span>Inspect Waterfall</span>
          </button>
        )}
      </div>
    </div>
  );
}
