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
import { type ReactNode, useMemo, useState } from "react";
import { toast } from "sonner";
import type { ProcessTrace } from "@/api/types";
import {
  ConcentricRings,
  DonutChart,
  KpiSparklineCard,
  SplineAreaChart,
} from "@/components/infographics/LiveInfographics";
import { ScrollArea } from "@/components/scroll/ScrollArea";
import { SplitPaneCurtain } from "@/components/shell/SplitPaneCurtain";
import { SpatialWidgetGrid, type SpatialWidgetSpec } from "@/components/spatial/SpatialWidgetGrid";
import { useI18n } from "@/i18n/useI18n";
import { cn } from "@/shared/lib/cn";
import { FOCUS_RING } from "@/shared/lib/focusRing";
import { SLIDE_LOGS, SLIDE_PIPELINE, useConsoleStore } from "@/store/useConsoleStore";
import { activeAlerts, selectRecentAlerts } from "./alertRows";
import { EmptyNote, RecentActivityPanel, ServiceHealthMatrixPanel } from "./OverviewPanels";
import { computeOverviewMetrics, formatMs, formatPercent, traceSeries } from "./overviewMetrics";
import { classifyService } from "./serviceHealth";

type OverviewMode = "executive" | "spatial";

const CATEGORY_COLORS: Record<string, string> = {
  services: "#2a9d8f",
  docker: "#4f8fd6",
  admin: "#8a7fd1",
  android: "#5bb37f",
  xtask: "#c77aa6",
  stand: "#5fb0c4",
  tests: "#7f8fb3",
  reports: "#d07a6e",
};

const TOOL_BUTTON = cn(
  FOCUS_RING,
  "inline-flex h-7 shrink-0 items-center gap-1.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 text-[11.5px] font-medium text-[var(--fg-secondary)] hover:border-[var(--accent-border)] hover:text-[var(--fg-primary)]",
);

function Card({
  title,
  meta,
  className,
  children,
}: {
  title: string;
  meta?: ReactNode;
  className?: string;
  children: ReactNode;
}) {
  return (
    <section
      aria-label={title}
      className={cn(
        "card-hover flex min-w-0 flex-col gap-3 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-card)] p-3.5",
        className,
      )}
    >
      <div className="flex min-h-5 items-center justify-between gap-2">
        <h3
          className="truncate text-[11px] font-medium tracking-wide text-[var(--fg-secondary)] uppercase"
          title={title}
        >
          {title}
        </h3>
        {meta && (
          <span className="shrink-0 font-mono text-[10.5px] text-[var(--fg-muted)] tabular-nums">
            {meta}
          </span>
        )}
      </div>
      {children}
    </section>
  );
}

export function OverviewWorkspace() {
  const { t } = useI18n();
  const o = t.overview;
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

  const metrics = useMemo(
    () => computeOverviewMetrics({ status, healthServices, traces, entries }),
    [entries, healthServices, status, traces],
  );

  const serviceCounts = useMemo(() => {
    const states = (healthServices?.services ?? []).map((row) => classifyService(row).state);
    return {
      degraded: states.filter((s) => s === "degraded").length,
      down: states.filter((s) => s === "down").length,
    };
  }, [healthServices]);

  const latency = useMemo(() => traceSeries(traces), [traces]);

  const splineSeries = useMemo(
    () => [
      {
        id: "latency",
        label: o.latencySeries,
        color: "var(--accent)",
        values: latency.latency,
      },
    ],
    [latency.latency, o.latencySeries],
  );

  const donutSegments = useMemo(() => {
    const fromStatus = (status?.categories ?? []).map((c) => ({
      id: c.category,
      label: c.category,
      value: c.entry_count,
      color: CATEGORY_COLORS[c.category] ?? "var(--accent)",
    }));
    if (fromStatus.some((s) => s.value > 0)) return fromStatus;
    const counts = new Map<string, number>();
    for (const e of entries) counts.set(e.category, (counts.get(e.category) ?? 0) + 1);
    return Array.from(counts, ([cat, value]) => ({
      id: cat,
      label: cat,
      value,
      color: CATEGORY_COLORS[cat] ?? "var(--accent)",
    }));
  }, [entries, status?.categories]);

  const recentAlerts = useMemo(() => selectRecentAlerts(entries), [entries]);
  const promAlerts = useMemo(() => activeAlerts(alerts?.alerts), [alerts?.alerts]);
  const recentFlows = useMemo<ProcessTrace[]>(
    () => [...traces].sort((a, b) => b.updated_at.localeCompare(a.updated_at)).slice(0, 12),
    [traces],
  );

  const inspectAlert = (entryId: number) => {
    const entry = entries.find((e) => e.id === entryId);
    if (entry) setInspectedEntry(entry);
  };

  const handleQuickSimulate = async () => {
    setSimulating(true);
    try {
      await runSimulation("happy_payment");
      toast.success(`${t.toasts.simulationStarted}: happy_payment`);
    } catch (err) {
      toast.error(
        `${t.toasts.errorPrefix}: ${err instanceof Error ? err.message : o.simulationFailed}`,
      );
    } finally {
      setSimulating(false);
    }
  };

  const servicesCaption = metrics.probed
    ? `${metrics.services.numerator}/${metrics.services.denominator} · ${serviceCounts.degraded} ${o.degraded} · ${serviceCounts.down} ${o.down}`
    : o.awaitingProbes;
  const p90Caption = `${o.p90} ${formatMs(metrics.p90LatencyMs)}${
    metrics.p90Source === "gateway"
      ? ` · ${o.sourceMetrics}`
      : metrics.p90Source === "traces"
        ? ` · ${o.sourceTraces}`
        : ""
  }`;
  const paymentsCaption =
    metrics.payments.pct === null
      ? o.noData
      : `${metrics.payments.numerator}/${metrics.payments.denominator} · ${metrics.paymentsStuck} ${o.stuck}`;

  const rings = [
    { label: o.servicesUp, value: metrics.services.pct, color: "var(--status-success)" },
    { label: o.matchRate, value: metrics.matchPct, color: "var(--accent)" },
    { label: o.paymentsApproved, value: metrics.payments.pct, color: "var(--status-info)" },
  ];

  const prometheusBanner =
    promAlerts.length > 0 ? (
      <div
        role="alert"
        className="flex flex-wrap items-center gap-2 rounded-xl border border-[var(--status-danger-border)] bg-[var(--status-danger-bg)] px-3 py-2"
      >
        <ShieldAlert className="h-4 w-4 shrink-0 text-[var(--status-danger)]" aria-hidden="true" />
        <span className="font-mono text-[11px] font-bold text-[var(--status-danger)]">
          {o.prometheusAlerts} ({promAlerts.length})
        </span>
        <ul className="flex flex-wrap items-center gap-1.5">
          {promAlerts.slice(0, 4).map((alert) => (
            <li
              key={alert.key}
              className="inline-flex items-center gap-1 rounded-full border border-[var(--status-danger-border)] bg-[var(--bg-card)] px-2 py-0.5 font-mono text-[10.5px] text-[var(--fg-primary)]"
              title={alert.summary ?? undefined}
            >
              <AlertTriangle className="h-3 w-3 text-[var(--status-danger)]" aria-hidden="true" />
              {alert.name}
              {alert.severity && ` · ${alert.severity}`}
              {` · ${alert.state}`}
            </li>
          ))}
        </ul>
      </div>
    ) : alerts?.prometheusConfigured && !alerts.prometheusConnected ? (
      <div
        role="status"
        className="flex items-center gap-2 rounded-xl border border-[var(--status-warning-border)] bg-[var(--status-warning-bg)] px-3 py-2 text-[11.5px] text-[var(--status-warning)]"
      >
        <AlertTriangle className="h-4 w-4 shrink-0" aria-hidden="true" />
        {o.prometheusDown}
      </div>
    ) : null;

  const prometheusNote = !alerts?.prometheusConfigured
    ? o.prometheusOff
    : !alerts.prometheusConnected
      ? o.prometheusDown
      : o.noPrometheusAlerts;

  const spatialWidgets: SpatialWidgetSpec[] = [
    {
      id: "kpi-pulse",
      title: o.servicesHealthy,
      badge: formatPercent(metrics.services.pct),
      defaultRect: { x: 0, y: 0, w: 6, h: 2 },
      minW: 4,
      minH: 2,
      renderContent: () => (
        <dl className="grid grid-cols-2 gap-2">
          <div className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-2">
            <dt className="text-[10px] text-[var(--fg-muted)]">{o.servicesHealthy}</dt>
            <dd className="font-mono text-lg font-bold text-[var(--fg-primary)]">
              {metrics.probed
                ? `${metrics.services.numerator}/${metrics.services.denominator}`
                : "—"}
            </dd>
          </div>
          <div className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-2">
            <dt className="text-[10px] text-[var(--fg-muted)]">{o.traces}</dt>
            <dd className="font-mono text-lg font-bold text-[var(--accent)]">
              {metrics.traceCount} · {formatMs(metrics.p90LatencyMs)}
            </dd>
          </div>
        </dl>
      ),
    },
    {
      id: "active-alerts",
      title: o.prometheusAlerts,
      badge: String(promAlerts.length),
      defaultRect: { x: 6, y: 0, w: 6, h: 2 },
      minW: 4,
      minH: 2,
      renderContent: () =>
        promAlerts.length > 0 ? (
          <ul className="flex flex-col gap-1.5">
            {promAlerts.slice(0, 4).map((a) => (
              <li
                key={a.key}
                className="flex items-center justify-between gap-2 rounded-lg border border-[var(--status-danger-border)] bg-[var(--status-danger-bg)] px-2 py-1 text-[11px]"
              >
                <span className="truncate font-semibold text-[var(--status-danger)]">{a.name}</span>
                <span className="font-mono text-[10px] text-[var(--fg-secondary)]">
                  {[a.severity, a.state].filter(Boolean).join(" · ")}
                </span>
              </li>
            ))}
          </ul>
        ) : (
          <EmptyNote>{prometheusNote}</EmptyNote>
        ),
    },
    {
      id: "latency-spline",
      title: o.latencyTrend,
      badge: `${o.p90} ${formatMs(metrics.p90LatencyMs)}`,
      defaultRect: { x: 0, y: 2, w: 7, h: 3 },
      minW: 4,
      minH: 2,
      renderContent: () => (
        <SplineAreaChart
          series={splineSeries}
          labels={latency.labels}
          height={150}
          ariaLabel={o.latencyTrend}
          emptyLabel={o.notEnoughTraces}
        />
      ),
    },
    {
      id: "service-health",
      title: o.healthMatrix,
      badge: formatPercent(metrics.services.pct),
      defaultRect: { x: 7, y: 2, w: 5, h: 3 },
      minW: 4,
      minH: 2,
      renderContent: () => (
        <ServiceHealthMatrixPanel
          serviceRows={healthServices?.services ?? null}
          checkedAt={healthServices?.checkedAt ?? null}
          onSelectService={openServiceInLogs}
        />
      ),
    },
    {
      id: "recent-activity",
      title: o.activityTitle,
      badge: `${recentAlerts.length} · ${recentFlows.length}`,
      defaultRect: { x: 0, y: 5, w: 12, h: 3 },
      minW: 4,
      minH: 2,
      renderContent: () => (
        <RecentActivityPanel
          recentAlerts={recentAlerts}
          recentFlows={recentFlows}
          onInspectAlert={inspectAlert}
          onSelectTrace={openTraceInTraces}
        />
      ),
    },
  ];

  const outDirectory = status?.out_directory ?? "out/";

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="flex shrink-0 items-center gap-2 border-b border-[var(--border-subtle)] px-3 py-2">
        <div className="flex min-w-0 flex-1 items-center gap-2">
          <span
            className="inline-flex min-w-0 items-center gap-1.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 py-1 font-mono text-[11px] text-[var(--fg-secondary)]"
            title={`${o.outDirectory}: ${outDirectory}`}
          >
            <FolderOpen className="h-3.5 w-3.5 shrink-0 text-[var(--accent)]" aria-hidden="true" />
            <span className="sr-only">{o.outDirectory}:</span>
            <span className="truncate">{outDirectory}</span>
          </span>
          <span
            className="hidden shrink-0 items-center gap-1 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 py-1 font-mono text-[10.5px] text-[var(--fg-secondary)] lg:inline-flex"
            title={o.logLevel}
          >
            <span className="text-[var(--fg-muted)]">local</span>
            <strong className="text-[var(--fg-primary)]">{status?.log_level.local ?? "—"}</strong>
            <span className="text-[var(--fg-muted)]">· docker</span>
            <strong className="text-[var(--fg-primary)]">{status?.log_level.docker ?? "—"}</strong>
          </span>
        </div>

        <div className="flex shrink-0 items-center gap-1.5">
          <button
            type="button"
            disabled={simulating}
            aria-busy={simulating}
            onClick={() => void handleQuickSimulate()}
            title={o.simulateHint}
            className={cn(
              FOCUS_RING,
              "inline-flex h-7 shrink-0 items-center gap-1.5 rounded-lg bg-[var(--accent)] px-2.5 text-[11.5px] font-semibold text-[var(--accent-on)] disabled:opacity-50",
            )}
          >
            <Play className="h-3 w-3" aria-hidden="true" />
            <span>{o.simulate}</span>
          </button>
          <button
            type="button"
            onClick={() => setActiveSlide(SLIDE_LOGS)}
            className={TOOL_BUTTON}
            aria-label={o.openLogs}
          >
            <Radio className="h-3 w-3 text-[var(--accent)]" aria-hidden="true" />
            <span className="hidden xl:inline">{o.openLogs}</span>
          </button>
          <button
            type="button"
            onClick={() => setActiveSlide(SLIDE_PIPELINE)}
            className={TOOL_BUTTON}
            aria-label={o.openPipeline}
          >
            <Workflow className="h-3 w-3 text-[var(--accent)]" aria-hidden="true" />
            <span className="hidden xl:inline">{o.openPipeline}</span>
          </button>
          {grafanaUrl && (
            <a
              href={grafanaUrl}
              target="_blank"
              rel="noreferrer"
              className={TOOL_BUTTON}
              aria-label={o.openGrafana}
            >
              <ExternalLink className="h-3 w-3" aria-hidden="true" />
              <span className="hidden xl:inline">{o.openGrafana}</span>
            </a>
          )}
          <fieldset
            aria-label={o.viewMode}
            className="ml-1 inline-flex shrink-0 items-center rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-0.5"
          >
            {(
              [
                ["executive", o.modeExecutive, LayoutDashboard],
                ["spatial", o.modeSpatial, LayoutGrid],
              ] as const
            ).map(([id, label, Icon]) => (
              <button
                key={id}
                type="button"
                aria-pressed={mode === id}
                aria-label={label}
                onClick={() => setMode(id)}
                className={cn(
                  FOCUS_RING,
                  "inline-flex items-center gap-1 rounded-md px-2 py-1 text-[11px] font-medium",
                  mode === id
                    ? "bg-[var(--accent-soft)] text-[var(--accent)]"
                    : "text-[var(--fg-muted)] hover:text-[var(--fg-primary)]",
                )}
              >
                <Icon className="h-3 w-3" aria-hidden="true" />
                <span className="hidden 2xl:inline">{label}</span>
              </button>
            ))}
          </fieldset>
        </div>
      </div>

      {mode === "spatial" ? (
        <div className="min-h-0 flex-1 p-3">
          <SpatialWidgetGrid widgets={spatialWidgets} />
        </div>
      ) : (
        <ScrollArea className="flex-1" data-testid="overview-scroll">
          <div className="@container flex flex-col gap-3 p-3">
            {prometheusBanner}

            <div className="grid grid-cols-1 gap-3 @xl:grid-cols-2 @5xl:grid-cols-4">
              <KpiSparklineCard
                label={o.servicesHealthy}
                value={metrics.services.pct}
                unit="%"
                caption={servicesCaption}
                series={[]}
                color="var(--status-success)"
              />
              <KpiSparklineCard
                label={o.traces}
                value={metrics.traceCount}
                caption={p90Caption}
                series={latency.latency}
                color="var(--accent)"
              />
              <KpiSparklineCard
                label={o.paymentsApproved}
                value={metrics.payments.pct}
                unit="%"
                caption={paymentsCaption}
                series={[]}
                color="var(--status-info)"
              />
              <KpiSparklineCard
                label={o.errorsWarnings}
                value={null}
                valueText={`${metrics.errorCount} / ${metrics.warnCount}`}
                caption={`${metrics.livenessRefusals} ${o.livenessRefusals}`}
                series={[]}
                color={metrics.errorCount > 0 ? "var(--status-danger)" : "var(--status-warning)"}
              />
            </div>

            <div className="grid grid-cols-1 gap-3 @4xl:grid-cols-12">
              <Card
                title={o.latencyTrend}
                meta={`${o.p90} ${formatMs(metrics.p90LatencyMs)}`}
                className="@4xl:col-span-5"
              >
                <SplineAreaChart
                  series={splineSeries}
                  labels={latency.labels}
                  height={150}
                  ariaLabel={o.latencyTrend}
                  emptyLabel={o.notEnoughTraces}
                />
              </Card>
              <Card title={o.slaTitle} className="@4xl:col-span-3">
                <div className="flex flex-1 items-center justify-center">
                  <ConcentricRings size={124} rings={rings} ariaLabel={o.slaTitle} />
                </div>
              </Card>
              <Card title={o.categoryTitle} className="@4xl:col-span-4">
                <div className="flex flex-1 items-center justify-center">
                  <DonutChart
                    segments={donutSegments}
                    size={124}
                    centerLabel={o.logsCenter}
                    emptyLabel={o.categoryEmpty}
                  />
                </div>
              </Card>
            </div>

            <div className="h-[340px] shrink-0">
              <SplitPaneCurtain
                storageKey="facepay.overview.split"
                initialRatio={50}
                minFirstPx={300}
                minSecondPx={300}
                firstLabel={o.healthMatrix}
                secondLabel={o.activityTitle}
                first={
                  <ServiceHealthMatrixPanel
                    serviceRows={healthServices?.services ?? null}
                    checkedAt={healthServices?.checkedAt ?? null}
                    onSelectService={openServiceInLogs}
                  />
                }
                second={
                  <RecentActivityPanel
                    recentAlerts={recentAlerts}
                    recentFlows={recentFlows}
                    onInspectAlert={inspectAlert}
                    onSelectTrace={openTraceInTraces}
                  />
                }
              />
            </div>
          </div>
        </ScrollArea>
      )}
    </div>
  );
}
