import {
  Background,
  Controls,
  type Edge,
  MarkerType,
  ReactFlow,
  useReactFlow,
} from "@xyflow/react";
import "@xyflow/react/dist/style.css";
import { GitBranch, Loader2, Play, Square, Trash2 } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { toast } from "sonner";
import type { ProcessTrace, SimulationScenario } from "@/api/types";
import { useI18n } from "@/i18n/useI18n";
import { cn } from "@/shared/lib/cn";
import {
  FOCUS_RING,
  TOOLBAR_BUTTON,
  TOOLBAR_BUTTON_IDLE,
  TOOLBAR_CONTROL,
  usePrefersReducedMotion,
} from "@/shared/lib/controls";
import { isDarkTheme } from "@/store/preferences";
import { SLIDE_PIPELINE, useConsoleStore } from "@/store/useConsoleStore";
import { type PipelineFlowNode, PipelineNodeCard } from "./PipelineNodeCard";
import {
  activeHopNode,
  buildPipelineEdges,
  buildPipelineNodes,
  nextHopIndex,
  traceNodeIds,
} from "./pipelineGraph";

type RunnableScenario = Exclude<SimulationScenario, "clear">;

const NODE_TYPES = { pipelineNode: PipelineNodeCard };
const HOP_INTERVAL_MS = 850;
const FIT_VIEW_OPTIONS = { padding: "28px", maxZoom: 1.15 } as const;
const RECENT_FLOW_COUNT = 10;

function FitViewController({ active }: { active: boolean }) {
  const { fitView } = useReactFlow();

  useEffect(() => {
    if (!active) return;
    const frame = window.requestAnimationFrame(() => {
      void fitView(FIT_VIEW_OPTIONS);
    });
    return () => window.cancelAnimationFrame(frame);
  }, [active, fitView]);

  return null;
}

export function PipelineWorkspace() {
  const { t } = useI18n();
  const topology = useConsoleStore((s) => s.topology);
  const colorMode = useConsoleStore((s) => (isDarkTheme(s.theme) ? "dark" : "light"));
  const traces = useConsoleStore((s) => s.traces);
  const hasSimulated = useConsoleStore((s) => s.entries.some((entry) => entry.simulated));
  const selectedTraceId = useConsoleStore((s) => s.selectedTraceId);
  const pendingReplayTraceId = useConsoleStore((s) => s.pendingReplayTraceId);
  const slideActive = useConsoleStore((s) => s.activeSlide === SLIDE_PIPELINE);

  const setSelectedTraceId = useConsoleStore((s) => s.setSelectedTraceId);
  const consumePendingReplayTraceId = useConsoleStore((s) => s.consumePendingReplayTraceId);
  const runSimulation = useConsoleStore((s) => s.runSimulation);
  const clearSimulation = useConsoleStore((s) => s.clearSimulation);
  const openServiceInLogs = useConsoleStore((s) => s.openServiceInLogs);
  const openTraceInTraces = useConsoleStore((s) => s.openTraceInTraces);

  const reducedMotion = usePrefersReducedMotion();
  const canvasRef = useRef<HTMLDivElement | null>(null);
  const [canvasSize, setCanvasSize] = useState("0x0");
  const [scenario, setScenario] = useState<RunnableScenario>("happy_payment");
  const [pending, setPending] = useState<"run" | "clear" | null>(null);
  const [animating, setAnimating] = useState(false);
  const [activeHopIdx, setActiveHopIdx] = useState(-1);

  const scenarios: ReadonlyArray<{ value: RunnableScenario; label: string }> = [
    { value: "happy_payment", label: t.commandPalette.actions.simHappyPayment },
    { value: "spoof_blocked", label: t.commandPalette.actions.simSpoofBlocked },
    { value: "enrollment", label: t.commandPalette.actions.simEnrollment },
    { value: "bank_decline", label: t.commandPalette.actions.simBankDecline },
  ];

  useEffect(() => {
    const node = canvasRef.current;
    if (!node || typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver((items) => {
      const rect = items[0]?.contentRect;
      if (rect) setCanvasSize(`${Math.round(rect.width)}x${Math.round(rect.height)}`);
    });
    observer.observe(node);
    return () => observer.disconnect();
  }, []);

  const recentTraces = useMemo(() => [...traces].reverse().slice(0, RECENT_FLOW_COUNT), [traces]);

  const activeTrace: ProcessTrace | null = useMemo(() => {
    if (selectedTraceId) {
      const found = traces.find((tr) => tr.request_id === selectedTraceId);
      if (found) return found;
    }
    return recentTraces[0] ?? null;
  }, [recentTraces, selectedTraceId, traces]);

  useEffect(() => {
    if (!pendingReplayTraceId) return;
    const reqId = consumePendingReplayTraceId();
    if (reqId) {
      setSelectedTraceId(reqId);
      setActiveHopIdx(0);
      setAnimating(true);
    }
  }, [consumePendingReplayTraceId, pendingReplayTraceId, setSelectedTraceId]);

  const hopCount = activeTrace?.hops.length ?? 0;

  useEffect(() => {
    if (!animating || hopCount === 0) {
      if (!animating) setActiveHopIdx(-1);
      return;
    }
    const timer = setInterval(() => {
      setActiveHopIdx((prev) => nextHopIndex(prev, hopCount));
    }, HOP_INTERVAL_MS);
    return () => clearInterval(timer);
  }, [animating, hopCount]);

  const pulseNode = animating ? activeHopNode(activeTrace, activeHopIdx) : "";
  const traceNodes = useMemo(() => traceNodeIds(activeTrace), [activeTrace]);

  const nodes = useMemo<PipelineFlowNode[]>(
    () =>
      buildPipelineNodes(topology).map((model) => ({
        id: model.id,
        type: "pipelineNode",
        position: model.position,
        data: {
          nodeId: model.id,
          label: model.label,
          role: model.role,
          status: model.status,
          requests: model.requests,
          avgMs: model.avgMs,
          p90Ms: model.p90Ms,
          errors: model.errors,
          warns: model.warns,
          activePulse:
            pulseNode === model.id || (animating && pulseNode === "" && traceNodes.has(model.id)),
          openLabel: t.pipeline.openNodeLogs,
          requestsLabel: t.pipeline.requestsShort,
          onSelect: openServiceInLogs,
        },
      })),
    [animating, openServiceInLogs, pulseNode, t.pipeline, topology, traceNodes],
  );

  const edges = useMemo<Edge[]>(
    () =>
      buildPipelineEdges(topology, activeTrace).map((model) => {
        const highlight = animating && model.inTrace;
        return {
          id: model.id,
          source: model.source,
          target: model.target,
          sourceHandle: model.sourceHandle,
          targetHandle: model.targetHandle,
          type: "smoothstep",
          label: model.label,
          ariaLabel: `${model.source} → ${model.target}: ${model.fullLabel}`,
          animated: highlight && !reducedMotion,
          focusable: false,
          markerEnd: {
            type: MarkerType.ArrowClosed,
            color: highlight ? "var(--accent)" : "var(--border-strong)",
          },
          style: {
            stroke: highlight ? "var(--accent)" : "var(--border-strong)",
            strokeWidth: highlight ? 2 : 1.25,
          },
          labelStyle: {
            fill: highlight ? "var(--accent)" : "var(--fg-secondary)",
            fontSize: 10,
            fontFamily: "var(--font-term)",
            fontWeight: 600,
          },
          labelBgPadding: [5, 3] as [number, number],
          labelBgBorderRadius: 4,
          labelBgStyle: {
            fill: "var(--bg-card)",
            fillOpacity: 0.96,
            stroke: "var(--border-subtle)",
            strokeWidth: 1,
          },
        };
      }),
    [activeTrace, animating, reducedMotion, topology],
  );

  const handleRunSimulation = async () => {
    setPending("run");
    try {
      await runSimulation(scenario);
      toast.success(`${t.toasts.simulationStarted}: ${scenario}`);
      setSelectedTraceId(null);
      setActiveHopIdx(0);
      setAnimating(true);
    } catch (err) {
      toast.error(`${t.toasts.errorPrefix}: ${err instanceof Error ? err.message : scenario}`);
    } finally {
      setPending(null);
    }
  };

  const handleClearSim = async () => {
    setPending("clear");
    try {
      await clearSimulation();
      setAnimating(false);
      setActiveHopIdx(-1);
      toast.success(t.toasts.simulationCleared);
    } catch (err) {
      toast.error(
        `${t.toasts.errorPrefix}: ${err instanceof Error ? err.message : t.pipeline.clearSimulated}`,
      );
    } finally {
      setPending(null);
    }
  };

  const busy = pending !== null;
  const animateDisabled = !activeTrace || hopCount === 0;
  const legend = [
    { label: t.pipeline.legendIdle, color: "var(--fg-muted)" },
    { label: t.pipeline.legendHealthy, color: "var(--status-success)" },
    { label: t.pipeline.legendWarning, color: "var(--status-warning)" },
    { label: t.pipeline.legendError, color: "var(--status-danger)" },
  ];

  return (
    <div className="flex h-full min-h-0 flex-col gap-2.5 p-3.5">
      <div className="glass-panel flex flex-wrap items-center justify-between gap-2 rounded-xl px-3 py-2">
        <div className="flex flex-wrap items-center gap-1.5">
          <select
            aria-label={t.pipeline.scenarioLabel}
            title={t.pipeline.scenarioLabel}
            value={scenario}
            disabled={busy}
            onChange={(e) => setScenario(e.target.value as RunnableScenario)}
            className={cn(TOOLBAR_CONTROL, FOCUS_RING, "text-[11.5px]")}
          >
            {scenarios.map((item) => (
              <option key={item.value} value={item.value}>
                {item.label}
              </option>
            ))}
          </select>

          <button
            type="button"
            disabled={busy}
            aria-busy={pending === "run"}
            onClick={() => void handleRunSimulation()}
            className={cn(TOOLBAR_BUTTON, FOCUS_RING, "border-transparent font-semibold")}
            style={{ background: "var(--accent)", color: "var(--accent-on)" }}
          >
            {pending === "run" ? (
              <Loader2
                className="h-3 w-3 animate-spin motion-reduce:animate-none"
                aria-hidden="true"
              />
            ) : (
              <Play className="h-3 w-3" aria-hidden="true" />
            )}
            <span>{pending === "run" ? t.pipeline.running : t.pipeline.runSimulation}</span>
          </button>

          <span title={animateDisabled ? t.pipeline.animateDisabled : undefined}>
            <button
              type="button"
              disabled={animateDisabled}
              aria-pressed={animating}
              aria-describedby={animateDisabled ? "pipeline-animate-reason" : undefined}
              onClick={() => {
                if (animating) {
                  setAnimating(false);
                } else {
                  setActiveHopIdx(0);
                  setAnimating(true);
                }
              }}
              className={cn(
                TOOLBAR_BUTTON,
                FOCUS_RING,
                animating
                  ? "border-[var(--status-warning-border)] bg-[var(--status-warning-bg)] text-[var(--status-warning)]"
                  : TOOLBAR_BUTTON_IDLE,
              )}
            >
              {animating ? (
                <Square className="h-3 w-3" aria-hidden="true" />
              ) : (
                <Play className="h-3 w-3" aria-hidden="true" />
              )}
              <span>{animating ? t.pipeline.stopAnimation : t.pipeline.animateFlow}</span>
            </button>
          </span>
          {animateDisabled && (
            <span id="pipeline-animate-reason" className="sr-only">
              {t.pipeline.animateDisabled}
            </span>
          )}

          <span title={!hasSimulated && !busy ? t.pipeline.clearDisabled : undefined}>
            <button
              type="button"
              disabled={busy || !hasSimulated}
              aria-busy={pending === "clear"}
              onClick={() => void handleClearSim()}
              className={cn(
                TOOLBAR_BUTTON,
                TOOLBAR_BUTTON_IDLE,
                FOCUS_RING,
                "hover:border-[var(--status-danger-border)] hover:text-[var(--status-danger)]",
              )}
            >
              {pending === "clear" ? (
                <Loader2
                  className="h-3 w-3 animate-spin motion-reduce:animate-none"
                  aria-hidden="true"
                />
              ) : (
                <Trash2 className="h-3 w-3" aria-hidden="true" />
              )}
              <span>{pending === "clear" ? t.pipeline.clearing : t.pipeline.clearSimulated}</span>
            </button>
          </span>
        </div>

        <ul className="flex items-center gap-3 font-mono text-[10.5px] text-[var(--fg-muted)]">
          {legend.map((item) => (
            <li key={item.label} className="inline-flex items-center gap-1.5">
              <span
                className="h-2 w-2 rounded-full"
                style={{ backgroundColor: item.color }}
                aria-hidden="true"
              />
              <span>{item.label}</span>
            </li>
          ))}
        </ul>
      </div>

      <section
        ref={canvasRef}
        aria-label={t.pipeline.graphLabel}
        className="relative min-h-0 flex-1 overflow-hidden rounded-xl border border-[var(--border-subtle)] bg-[var(--canvas-bg)]"
      >
        {!topology && (
          <p className="absolute top-2 left-3 z-10 font-mono text-[10.5px] text-[var(--fg-muted)]">
            {t.pipeline.topologyOffline}
          </p>
        )}
        <ReactFlow
          nodes={nodes}
          edges={edges}
          nodeTypes={NODE_TYPES}
          forceColorMode={colorMode}
          fitView
          fitViewOptions={FIT_VIEW_OPTIONS}
          minZoom={0.3}
          maxZoom={1.6}
          proOptions={{ hideAttribution: true }}
          nodesDraggable={false}
          nodesConnectable={false}
          elementsSelectable={false}
          zoomOnScroll={false}
          panOnScroll={false}
          preventScrolling={false}
        >
          <FitViewController key={canvasSize} active={slideActive} />
          <Background gap={22} size={1.2} color="var(--canvas-dot)" bgColor="var(--canvas-bg)" />
          <Controls showInteractive={false} />
        </ReactFlow>
      </section>

      <div className="glass-panel flex items-center gap-2 rounded-xl px-3 py-2">
        <span className="shrink-0 font-mono text-[10.5px] font-semibold uppercase tracking-wider text-[var(--fg-muted)]">
          {t.pipeline.recentFlows}
        </span>

        <div className="scroll-x flex min-w-0 flex-1 items-center gap-1.5 overflow-x-auto pb-0.5">
          {recentTraces.length === 0 ? (
            <span className="text-[11.5px] text-[var(--fg-muted)]">
              {t.pipeline.recentFlowsEmpty}
            </span>
          ) : (
            recentTraces.map((tr) => {
              const selected = activeTrace?.request_id === tr.request_id;
              return (
                <button
                  key={tr.request_id}
                  type="button"
                  aria-pressed={selected}
                  onClick={() => {
                    setSelectedTraceId(tr.request_id);
                    setActiveHopIdx(0);
                    setAnimating(true);
                  }}
                  className={cn(
                    "flex shrink-0 items-center gap-2 rounded-lg border px-2.5 py-1 font-mono text-[10.5px] transition-colors",
                    FOCUS_RING,
                    selected
                      ? "border-[var(--accent-border)] bg-[var(--accent-soft)] text-[var(--fg-primary)]"
                      : "border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--fg-secondary)] hover:border-[var(--border-default)]",
                  )}
                >
                  <span className="font-bold text-[var(--accent)]">
                    {tr.request_id.slice(0, 12)}
                  </span>
                  <span>{tr.flow_kind}</span>
                  <span className="text-[var(--fg-muted)] tabular-nums">
                    {tr.total_duration_ms}ms
                  </span>
                </button>
              );
            })
          )}
        </div>

        {activeTrace && (
          <button
            type="button"
            onClick={() => openTraceInTraces(activeTrace.request_id)}
            className={cn(
              TOOLBAR_BUTTON,
              FOCUS_RING,
              "shrink-0 border-[var(--accent-border)] bg-[var(--accent-soft)] font-semibold text-[var(--accent)]",
            )}
          >
            <GitBranch className="h-3.5 w-3.5" aria-hidden="true" />
            <span>{t.pipeline.inspectWaterfall}</span>
          </button>
        )}
      </div>
    </div>
  );
}
