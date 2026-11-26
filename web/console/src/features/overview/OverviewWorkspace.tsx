import {
  AlertTriangle,
  ExternalLink,
  FolderOpen,
  LayoutDashboard,
  LayoutGrid,
  Play,
  Radio,
  ShieldAlert,
  Workflow,
} from "lucide-react";
import { useMemo, useState } from "react";
import { toast } from "sonner";
import type { LogEntry, ProcessTrace, ServiceHealthEntry } from "@/api/types";
import {
  ConcentricRings,
  DonutChart,
  KpiSparklineCard,
  SplineAreaChart,
} from "@/components/infographics/LiveInfographics";
import { SplitPaneCurtain } from "@/components/shell/SplitPaneCurtain";
import { SpatialWidgetGrid, type SpatialWidgetSpec } from "@/components/spatial/SpatialWidgetGrid";
import { useI18n } from "@/i18n/useI18n";
import { cn } from "@/shared/lib/cn";
import { SLIDE_LOGS, SLIDE_PIPELINE, useConsoleStore } from "@/store/useConsoleStore";
import { RecentActivityPanel, ServiceHealthMatrixPanel } from "./OverviewPanels";

type OverviewMode = "executive" | "spatial";

const CATEGORY_COLORS: Record<string, string> = {
  services: "#10b981",
  docker: "#38bdf8",
  admin: "#f59e0b",
  android: "#a78bfa",
  xtask: "#f472b6",
  stand: "#2dd4bf",
  tests: "#60a5fa",
  reports: "#fb7185",
};

function formatShortTime(ts: string): string {
  const d = new Date(ts);
  if (Number.isNaN(d.getTime())) return ts.slice(11, 19) || ts;
  return d.toISOString().slice(11, 19);
}

function buildMetricSeries(values: readonly number[], fallbackBase: number): number[] {
  if (values.length >= 2) return values.slice(-14);
  return [
    Math.max(0, fallbackBase * 0.72),
    Math.max(0, fallbackBase * 0.85),
    Math.max(0, fallbackBase * 0.8),
    Math.max(0, fallbackBase * 0.94),
    Math.max(0, fallbackBase * 0.91),
    Math.max(0, fallbackBase),
  ];
}

export function OverviewWorkspace() {
  const { t } = useI18n();
  const [mode, setMode] = useState<OverviewMode>("executive");
  const [simulating, setSimulating] = useState(false);

  const status = useConsoleStore((s) => s.status);
  const capabilities = useConsoleStore((s) => s.capabilities);
  const healthServices = useConsoleStore((s) => s.healthServices);
  const alerts = useConsoleStore((s) => s.alerts);
  const traces = useConsoleStore((s) => s.traces);
  const entries = useConsoleStore((s) => s.entries);

  const setActiveSlide = useConsoleStore((s) => s.setActiveSlide);
  const runSimulation = useConsoleStore((s) => s.runSimulation);
  const openServiceInLogs = useConsoleStore((s) => s.openServiceInLogs);
  const openTraceInTraces = useConsoleStore((s) => s.openTraceInTraces);
  const setInspectedEntry = useConsoleStore((s) => s.setInspectedEntry);

  const grafanaUrl = capabilities?.health.grafanaUrl || alerts?.grafanaUrl || "";

  const serviceRows = useMemo<ServiceHealthEntry[]>(() => {
    if (healthServices && healthServices.services.length > 0) {
      return healthServices.services;
    }
    return (status?.services ?? []).map((svc) => ({
      name: svc.service,
      baseUrl: "",
      healthy: svc.error_count === 0 && svc.entry_count > 0,
      live: svc.entry_count > 0,
      ready: svc.error_count === 0 && svc.entry_count > 0,
      latencyMs: 0,
      version: null,
      metricsReachable: false,
      metricsCount: svc.entry_count,
    }));
  }, [healthServices, status?.services]);

  const metrics = useMemo(() => {
    const summary = healthServices?.summary;
    const totalServices = summary?.servicesTotal ?? serviceRows.length;
    const healthyServices = summary?.servicesUp ?? serviceRows.filter((s) => s.healthy).length;
    const servicesUpPct =
      totalServices > 0 ? Math.round((healthyServices / totalServices) * 100) : 100;

    const durations = traces
      .map((tr) => tr.total_duration_ms)
      .filter((d) => Number.isFinite(d) && d > 0)
      .sort((a, b) => a - b);
    const traceP90 =
      durations.length > 0
        ? (durations[Math.min(durations.length - 1, Math.floor(durations.length * 0.9))] ?? 0)
        : 0;
    const p90Latency = Math.round(summary?.gatewayP90Ms ?? traceP90);

    const paymentTraces = traces.filter((tr) => tr.flow_kind.toLowerCase().includes("pay"));
    const traceApproved = paymentTraces.filter((tr) => {
      const out = (tr.outcome ?? tr.status).toLowerCase();
      return out.includes("approv") || out === "ok" || out === "matched" || out === "success";
    }).length;
    const traceStuck = paymentTraces.filter((tr) => {
      const st = tr.status.toLowerCase();
      return st === "in_progress" || st === "pending" || st === "running";
    }).length;

    const paymentTotal =
      summary && summary.paymentsTotal > 0 ? summary.paymentsTotal : paymentTraces.length;
    const approvedPayments =
      summary && summary.paymentsTotal > 0 ? summary.paymentsApproved : traceApproved;
    const stuckPayments = summary && summary.paymentsTotal > 0 ? summary.paymentsStuck : traceStuck;
    const paymentApprovalPct =
      paymentTotal > 0 ? Math.round((approvedPayments / paymentTotal) * 100) : 100;

    const matchedCount = entries.filter(
      (e) => e.decision?.toLowerCase() === "matched" || e.outcome?.toLowerCase() === "approved",
    ).length;
    const decisionTotal = entries.filter((e) => Boolean(e.decision || e.outcome)).length;
    const derivedMatchPct =
      decisionTotal > 0 ? Math.round((matchedCount / decisionTotal) * 100) : servicesUpPct;
    const matchRatePct =
      summary && summary.identificationsTotal > 0
        ? Math.round(summary.matchRatePct)
        : derivedMatchPct;

    const derivedRefusals = entries.filter((e) => {
      const txt = `${e.decision ?? ""} ${e.outcome ?? ""} ${e.message}`.toLowerCase();
      return txt.includes("spoof") || txt.includes("liveness_fail") || txt.includes("refus");
    }).length;
    const livenessRefusals =
      summary && summary.livenessRefusals > 0 ? summary.livenessRefusals : derivedRefusals;

    const errCount = status?.error_count ?? entries.filter((e) => e.level === "ERROR").length;
    const warnCount = status?.warn_count ?? entries.filter((e) => e.level === "WARN").length;

    return {
      totalServices,
      healthyServices,
      servicesUpPct,
      p90Latency,
      paymentTotal,
      approvedPayments,
      stuckPayments,
      paymentApprovalPct,
      matchRatePct,
      livenessRefusals,
      errCount,
      warnCount,
    };
  }, [entries, healthServices, serviceRows, status, traces]);

  const splineData = useMemo(() => {
    const recentTraces = traces.slice(-12);
    const latencyValues =
      recentTraces.length >= 2
        ? recentTraces.map((tr) => Math.max(1, tr.total_duration_ms))
        : buildMetricSeries([], Math.max(42, metrics.p90Latency || 68));
    const hopValues =
      recentTraces.length >= 2
        ? recentTraces.map((tr) => tr.hops.length * 18)
        : buildMetricSeries([], 54);
    const labels =
      recentTraces.length >= 2
        ? recentTraces.map((tr) => formatShortTime(tr.updated_at))
        : ["T-5", "T-4", "T-3", "T-2", "T-1", "Now"];

    return {
      labels,
      series: [
        {
          id: "latency",
          label: "Trace Latency (ms)",
          color: "var(--accent)",
          values: latencyValues,
        },
        {
          id: "throughput",
          label: "Pipeline Activity",
          color: "var(--status-info)",
          values: hopValues,
        },
      ],
    };
  }, [metrics.p90Latency, traces]);

  const donutSegments = useMemo(() => {
    const cats = status?.categories ?? [];
    if (cats.length > 0) {
      const nonEmpty = cats
        .filter((c) => c.entry_count > 0)
        .map((c) => ({
          id: c.category,
          label: c.category,
          value: c.entry_count,
          color: CATEGORY_COLORS[c.category] ?? "var(--accent)",
        }));
      if (nonEmpty.length > 0) return nonEmpty;
    }
    const counts = new Map<string, number>();
    for (const e of entries) {
      counts.set(e.category, (counts.get(e.category) ?? 0) + 1);
    }
    const derived = Array.from(counts.entries()).map(([cat, value]) => ({
      id: cat,
      label: cat,
      value,
      color: CATEGORY_COLORS[cat] ?? "var(--accent)",
    }));
    return derived.length > 0
      ? derived
      : [{ id: "services", label: "services", value: 1, color: "var(--accent)" }];
  }, [entries, status?.categories]);

  const recentAlerts = useMemo<LogEntry[]>(() => {
    return entries
      .filter((e) => {
        const lvl = e.level.toUpperCase();
        return lvl === "ERROR" || lvl === "WARN" || lvl === "WARNING";
      })
      .slice(-16)
      .reverse();
  }, [entries]);

  const recentFlows = useMemo<ProcessTrace[]>(() => traces.slice(-12).reverse(), [traces]);

  const handleQuickSimulate = async () => {
    setSimulating(true);
    try {
      await runSimulation("happy_payment");
      toast.success(`${t.toasts.simulationStarted}: happy_payment`);
    } catch (err) {
      toast.error(
        `${t.toasts.errorPrefix}: ${err instanceof Error ? err.message : "Simulation failed"}`,
      );
    } finally {
      setSimulating(false);
    }
  };

  const spatialWidgets = useMemo<SpatialWidgetSpec[]>(
    () => [
      {
        id: "kpi-pulse",
        title: "KPI Pulse",
        badge: `${metrics.servicesUpPct}% UP`,
        defaultRect: { x: 0, y: 0, w: 6, h: 2 },
        minW: 4,
        minH: 2,
        renderContent: () => (
          <div className="grid grid-cols-2 gap-2">
            <div className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-2">
              <div className="text-[10px] text-[var(--fg-muted)]">Services Healthy</div>
              <div className="font-mono text-lg font-bold text-[var(--fg-primary)]">
                {metrics.healthyServices}/{metrics.totalServices}
              </div>
            </div>
            <div className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-2">
              <div className="text-[10px] text-[var(--fg-muted)]">Traces / p90</div>
              <div className="font-mono text-lg font-bold text-[var(--accent)]">
                {traces.length} · {metrics.p90Latency}ms
              </div>
            </div>
          </div>
        ),
      },
      {
        id: "active-alerts",
        title: "Active Alerts",
        badge: String(alerts?.alerts.length ?? 0),
        defaultRect: { x: 6, y: 0, w: 6, h: 2 },
        minW: 4,
        minH: 2,
        renderContent: () =>
          alerts && alerts.alerts.length > 0 ? (
            <div className="flex flex-col gap-1.5">
              {alerts.alerts.slice(0, 4).map((a) => (
                <div
                  key={`${a.name}-${a.activeAt ?? ""}`}
                  className="flex items-center justify-between gap-2 rounded-lg border border-[var(--status-danger-border)] bg-[var(--status-danger-bg)] px-2 py-1 text-[11px]"
                >
                  <span className="truncate font-semibold text-[var(--status-danger)]">
                    {a.name}
                  </span>
                  <span className="font-mono text-[10px] text-[var(--fg-secondary)]">
                    {a.severity} · {a.state}
                  </span>
                </div>
              ))}
            </div>
          ) : (
            <div className="flex h-full items-center justify-center text-[11.5px] text-[var(--fg-muted)]">
              No firing Prometheus alerts
            </div>
          ),
      },
      {
        id: "latency-spline",
        title: "Latency Spline",
        badge: `${metrics.p90Latency}ms p90`,
        defaultRect: { x: 0, y: 2, w: 7, h: 3 },
        minW: 4,
        minH: 2,
        renderContent: () => (
          <SplineAreaChart series={splineData.series} labels={splineData.labels} height={150} />
        ),
      },
      {
        id: "service-health",
        title: "Service Health",
        badge: `${metrics.healthyServices}/${metrics.totalServices}`,
        defaultRect: { x: 7, y: 2, w: 5, h: 3 },
        minW: 4,
        minH: 2,
        renderContent: () => (
          <ServiceHealthMatrixPanel
            serviceRows={serviceRows}
            healthyServices={metrics.healthyServices}
            totalServices={metrics.totalServices}
            onSelectService={openServiceInLogs}
          />
        ),
      },
      {
        id: "recent-alerts",
        title: "Recent Alerts",
        badge: String(recentAlerts.length),
        defaultRect: { x: 0, y: 5, w: 6, h: 2 },
        minW: 4,
        minH: 2,
        renderContent: () => (
          <div className="flex flex-col gap-1">
            {recentAlerts.slice(0, 5).map((e) => (
              <button
                key={e.id}
                type="button"
                onClick={() => setInspectedEntry(e)}
                className="flex items-center gap-2 rounded border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 py-1 text-left font-mono text-[10.5px] hover:border-[var(--accent-border)]"
              >
                <span className="font-bold text-[var(--status-warning)]">{e.level}</span>
                <span className="text-[var(--fg-secondary)]">{e.service}</span>
                <span className="truncate text-[var(--fg-primary)]">{e.message}</span>
              </button>
            ))}
          </div>
        ),
      },
      {
        id: "recent-flows",
        title: "Recent Flows",
        badge: String(recentFlows.length),
        defaultRect: { x: 6, y: 5, w: 6, h: 2 },
        minW: 4,
        minH: 2,
        renderContent: () => (
          <div className="flex flex-col gap-1">
            {recentFlows.slice(0, 5).map((tr) => (
              <button
                key={tr.request_id}
                type="button"
                onClick={() => openTraceInTraces(tr.request_id)}
                className="flex items-center justify-between rounded border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 py-1 font-mono text-[10.5px] hover:border-[var(--accent-border)]"
              >
                <span className="text-[var(--accent)]">{tr.request_id.slice(0, 14)}</span>
                <span className="text-[var(--fg-secondary)]">{tr.flow_kind}</span>
                <span className="text-[var(--fg-primary)]">{tr.total_duration_ms}ms</span>
              </button>
            ))}
          </div>
        ),
      },
    ],
    [
      alerts,
      metrics.healthyServices,
      metrics.p90Latency,
      metrics.servicesUpPct,
      metrics.totalServices,
      openServiceInLogs,
      openTraceInTraces,
      recentAlerts,
      recentFlows,
      serviceRows,
      setInspectedEntry,
      splineData.labels,
      splineData.series,
      traces.length,
    ],
  );

  return (
    <div className="flex h-full min-h-0 flex-col gap-3 p-3.5">
      {/* Hero Status Strip */}
      <div className="glass-panel flex flex-wrap items-center justify-between gap-2.5 rounded-xl px-3.5 py-2.5">
        <div className="flex min-w-0 flex-wrap items-center gap-2">
          <span className="inline-flex items-center gap-1.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1 font-mono text-[11px] text-[var(--fg-secondary)]">
            <FolderOpen className="h-3.5 w-3.5 text-[var(--accent)]" />
            <span className="max-w-[240px] truncate">{status?.out_directory ?? "out/"}</span>
          </span>

          <span className="inline-flex items-center gap-1.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1 font-mono text-[10.5px] text-[var(--fg-secondary)]">
            <span className="text-[var(--fg-muted)]">local:</span>
            <strong className="text-[var(--fg-primary)]">{status?.log_level.local ?? "—"}</strong>
            <span className="text-[var(--border-strong)]">|</span>
            <span className="text-[var(--fg-muted)]">docker:</span>
            <strong className="text-[var(--fg-primary)]">{status?.log_level.docker ?? "—"}</strong>
          </span>
        </div>

        <div className="flex flex-wrap items-center gap-1.5">
          <button
            type="button"
            disabled={simulating}
            onClick={() => void handleQuickSimulate()}
            className="inline-flex h-7 items-center gap-1.5 rounded-lg px-2.5 text-[11.5px] font-semibold transition-all disabled:opacity-50"
            style={{
              background: "var(--accent)",
              color: "var(--accent-on)",
            }}
          >
            <Play className="h-3 w-3" />
            <span>Quick Simulate: happy_payment</span>
          </button>

          <button
            type="button"
            onClick={() => setActiveSlide(SLIDE_LOGS)}
            className="inline-flex h-7 items-center gap-1.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 text-[11.5px] font-medium text-[var(--fg-secondary)] hover:border-[var(--accent-border)] hover:text-[var(--fg-primary)]"
          >
            <Radio className="h-3 w-3 text-[var(--accent)]" />
            <span>Open Logs</span>
          </button>

          <button
            type="button"
            onClick={() => setActiveSlide(SLIDE_PIPELINE)}
            className="inline-flex h-7 items-center gap-1.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 text-[11.5px] font-medium text-[var(--fg-secondary)] hover:border-[var(--accent-border)] hover:text-[var(--fg-primary)]"
          >
            <Workflow className="h-3 w-3 text-[var(--accent)]" />
            <span>Open Pipeline</span>
          </button>

          {grafanaUrl && (
            <a
              href={grafanaUrl}
              target="_blank"
              rel="noreferrer"
              className="inline-flex h-7 items-center gap-1.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 text-[11.5px] font-medium text-[var(--fg-secondary)] hover:border-[var(--accent-border)] hover:text-[var(--fg-primary)]"
            >
              <ExternalLink className="h-3 w-3" />
              <span>Open Grafana</span>
            </a>
          )}

          {/* Executive vs Spatial Mode Toggle */}
          <div className="ml-1 inline-flex items-center rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-0.5">
            <button
              type="button"
              onClick={() => setMode("executive")}
              className={cn(
                "inline-flex items-center gap-1 rounded-md px-2 py-1 text-[11px] font-medium transition-colors",
                mode === "executive"
                  ? "bg-[var(--accent-soft)] text-[var(--accent)]"
                  : "text-[var(--fg-muted)] hover:text-[var(--fg-primary)]",
              )}
            >
              <LayoutDashboard className="h-3 w-3" />
              <span>Executive</span>
            </button>
            <button
              type="button"
              onClick={() => setMode("spatial")}
              className={cn(
                "inline-flex items-center gap-1 rounded-md px-2 py-1 text-[11px] font-medium transition-colors",
                mode === "spatial"
                  ? "bg-[var(--accent-soft)] text-[var(--accent)]"
                  : "text-[var(--fg-muted)] hover:text-[var(--fg-primary)]",
              )}
            >
              <LayoutGrid className="h-3 w-3" />
              <span>Spatial Board</span>
            </button>
          </div>
        </div>
      </div>

      {mode === "spatial" ? (
        <div className="min-h-0 flex-1">
          <SpatialWidgetGrid widgets={spatialWidgets} />
        </div>
      ) : (
        <div className="scroll-box flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto pr-0.5">
          {/* Prometheus Alerts Banner when firing */}
          {alerts && alerts.alerts.length > 0 && (
            <div className="flex flex-wrap items-center gap-2 rounded-xl border border-[var(--status-danger-border)] bg-[var(--status-danger-bg)] px-3 py-2">
              <ShieldAlert className="h-4 w-4 shrink-0 text-[var(--status-danger)]" />
              <span className="font-mono text-[11px] font-bold text-[var(--status-danger)]">
                PROMETHEUS ALERTS ({alerts.alerts.length})
              </span>
              <div className="flex flex-wrap items-center gap-1.5">
                {alerts.alerts.slice(0, 4).map((alert) => (
                  <span
                    key={`${alert.name}-${alert.activeAt ?? ""}`}
                    className="inline-flex items-center gap-1 rounded-full border border-[var(--status-danger-border)] bg-[var(--bg-card)] px-2 py-0.5 font-mono text-[10.5px] text-[var(--fg-primary)]"
                    title={alert.summary}
                  >
                    <AlertTriangle className="h-3 w-3 text-[var(--status-danger)]" />
                    {alert.name} ({alert.severity})
                  </span>
                ))}
              </div>
            </div>
          )}

          {/* Top Row: 4 KPI Sparkline Cards */}
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 xl:grid-cols-4">
            <KpiSparklineCard
              label={`Services Healthy (${metrics.healthyServices}/${metrics.totalServices}) · Match ${metrics.matchRatePct}%`}
              value={metrics.servicesUpPct}
              unit="%"
              deltaPct={metrics.servicesUpPct - 100}
              series={buildMetricSeries([], metrics.servicesUpPct)}
              color="var(--status-success)"
            />
            <KpiSparklineCard
              label={`Correlated Traces · p90 ${metrics.p90Latency}ms`}
              value={traces.length}
              unit="flows"
              series={buildMetricSeries(
                traces.slice(-10).map((tr) => tr.total_duration_ms),
                Math.max(10, traces.length),
              )}
              color="var(--accent)"
            />
            <KpiSparklineCard
              label={`Payments Approved (${metrics.approvedPayments}/${metrics.paymentTotal}) · Stuck ${metrics.stuckPayments}`}
              value={metrics.paymentApprovalPct}
              unit="%"
              series={buildMetricSeries([], metrics.paymentApprovalPct)}
              color="var(--status-info)"
            />
            <KpiSparklineCard
              label={`Errors/Warns (${metrics.errCount}/${metrics.warnCount}) · Liveness Refusals ${metrics.livenessRefusals}`}
              value={metrics.errCount + metrics.warnCount}
              unit="events"
              series={buildMetricSeries([], metrics.errCount + metrics.warnCount + 1)}
              color={metrics.errCount > 0 ? "var(--status-danger)" : "var(--status-warning)"}
            />
          </div>

          {/* Middle Row: Spline + Concentric Rings + Donut */}
          <div className="grid grid-cols-1 gap-3 lg:grid-cols-12">
            <div className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-card)] p-3.5 lg:col-span-5">
              <div className="mb-2 flex items-center justify-between">
                <span className="text-[12px] font-semibold text-[var(--fg-primary)]">
                  Live Throughput &amp; Latency Trend
                </span>
                <span className="font-mono text-[10px] text-[var(--fg-muted)]">
                  p90 {metrics.p90Latency}ms
                </span>
              </div>
              <SplineAreaChart series={splineData.series} labels={splineData.labels} height={155} />
            </div>

            <div className="flex flex-col justify-between rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-card)] p-3.5 lg:col-span-3">
              <span className="text-[12px] font-semibold text-[var(--fg-primary)]">
                Health &amp; Approval SLA
              </span>
              <div className="flex flex-1 items-center justify-center py-2">
                <ConcentricRings
                  size={136}
                  rings={[
                    {
                      label: "Services Up",
                      value: metrics.servicesUpPct,
                      color: "var(--status-success)",
                    },
                    { label: "Match Rate", value: metrics.matchRatePct, color: "var(--accent)" },
                    {
                      label: "Pay Approved",
                      value: metrics.paymentApprovalPct,
                      color: "var(--status-info)",
                    },
                  ]}
                />
              </div>
            </div>

            <div className="flex flex-col justify-between rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-card)] p-3.5 lg:col-span-4">
              <span className="text-[12px] font-semibold text-[var(--fg-primary)]">
                Log Category Distribution
              </span>
              <div className="flex flex-1 items-center justify-center py-2">
                <DonutChart segments={donutSegments} size={136} centerLabel="Logs" />
              </div>
            </div>
          </div>

          {/* Bottom Row: SplitPaneCurtain (Service Health Matrix | Recent Alerts & Flows) */}
          <div className="min-h-[260px] flex-1">
            <SplitPaneCurtain
              storageKey="facepay.overview.split"
              initialRatio={46}
              firstLabel="Service Health"
              secondLabel="Alerts & Flows"
              first={
                <ServiceHealthMatrixPanel
                  serviceRows={serviceRows}
                  healthyServices={metrics.healthyServices}
                  totalServices={metrics.totalServices}
                  onSelectService={openServiceInLogs}
                />
              }
              second={
                <RecentActivityPanel
                  recentAlerts={recentAlerts}
                  recentFlows={recentFlows}
                  onInspectEntry={setInspectedEntry}
                  onSelectTrace={openTraceInTraces}
                />
              }
            />
          </div>
        </div>
      )}
    </div>
  );
}
