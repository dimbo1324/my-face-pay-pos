import { Activity, ArrowUpRight, Server } from "lucide-react";
import type { ReactNode } from "react";
import type { ProcessTrace, ServiceHealthEntry } from "@/api/types";
import { ScrollArea } from "@/components/scroll/ScrollArea";
import { useI18n } from "@/i18n/useI18n";
import { cn } from "@/shared/lib/cn";
import { FOCUS_RING } from "@/shared/lib/focusRing";
import { type AlertRow, formatClock } from "./alertRows";
import { fillTemplate, formatMs } from "./overviewMetrics";
import {
  type DegradationReason,
  type ServiceState,
  SLOW_PROBE_MS,
  sortServicesBySeverity,
} from "./serviceHealth";

const STATE_TONE: Record<ServiceState, { fg: string; bg: string }> = {
  healthy: { fg: "var(--status-success)", bg: "var(--status-success-bg)" },
  degraded: { fg: "var(--status-warning)", bg: "var(--status-warning-bg)" },
  down: { fg: "var(--status-danger)", bg: "var(--status-danger-bg)" },
};

export function PanelHeader({
  icon,
  title,
  meta,
}: {
  icon: ReactNode;
  title: string;
  meta?: ReactNode;
}) {
  return (
    <div className="flex h-10 shrink-0 items-center justify-between gap-2 border-b border-[var(--border-subtle)] px-3">
      <h3 className="flex min-w-0 items-center gap-2 text-[12px] font-semibold text-[var(--fg-primary)]">
        {icon}
        <span className="truncate" title={title}>
          {title}
        </span>
      </h3>
      {meta && (
        <span
          className="min-w-0 shrink-[4] truncate font-mono text-[10.5px] text-[var(--fg-muted)] @max-xs:hidden"
          title={typeof meta === "string" ? meta : undefined}
        >
          {meta}
        </span>
      )}
    </div>
  );
}

export function EmptyNote({ children }: { children: ReactNode }) {
  return (
    <div className="rounded-lg border border-dashed border-[var(--border-subtle)] p-3 text-center text-[11px] text-[var(--fg-muted)]">
      {children}
    </div>
  );
}

export interface ServiceHealthMatrixPanelProps {
  serviceRows: readonly ServiceHealthEntry[] | null;
  checkedAt: string | null;
  onSelectService: (service: string) => void;
}

export function ServiceHealthMatrixPanel({
  serviceRows,
  checkedAt,
  onSelectService,
}: ServiceHealthMatrixPanelProps) {
  const { t } = useI18n();
  const o = t.overview;
  const rows = sortServicesBySeverity(serviceRows ?? []);
  const healthy = rows.filter((r) => r.health.state === "healthy").length;
  const stateLabel: Record<ServiceState, string> = {
    healthy: o.stateHealthy,
    degraded: o.stateDegraded,
    down: o.stateDown,
  };
  const reasonLabel: Record<DegradationReason, string> = {
    not_ready: o.reasonNotReady,
    slow: fillTemplate(o.reasonSlow, { ms: SLOW_PROBE_MS }),
    metrics_unreachable: o.reasonMetrics,
  };
  const checked = formatClock(checkedAt);

  return (
    <section className="flex h-full min-h-0 flex-col" aria-label={o.healthMatrix}>
      <PanelHeader
        icon={<Server className="h-3.5 w-3.5 text-[var(--accent)]" aria-hidden="true" />}
        title={o.healthMatrix}
        meta={
          rows.length > 0
            ? `${healthy}/${rows.length} ${o.stateHealthy}${checked ? ` · ${o.checkedAt} ${checked}` : ""}`
            : undefined
        }
      />

      <ScrollArea className="flex-1" viewportClassName="p-2">
        {serviceRows === null ? (
          <EmptyNote>{o.awaitingProbes}</EmptyNote>
        ) : rows.length === 0 ? (
          <EmptyNote>{o.healthEmpty}</EmptyNote>
        ) : (
          <ul className="grid grid-cols-1 gap-1.5 @2xl:grid-cols-2">
            {rows.map(({ entry, health }) => {
              const tone = STATE_TONE[health.state];
              const probeText = (ok: boolean, detail: string | null) =>
                ok ? "ok" : `${o.probeFailed}${detail ? ` (${detail})` : ""}`;
              const liveText = `${o.probeLive}: ${probeText(health.live === "ok", health.liveDetail)}`;
              const readyText = `${o.probeReady}: ${probeText(health.ready === "ok", health.readyDetail)}`;
              const reasonsText = health.reasons.map((r) => reasonLabel[r]).join(" · ");
              return (
                <li key={entry.name} className="@container min-w-0">
                  <button
                    type="button"
                    onClick={() => onSelectService(entry.name)}
                    aria-label={`${entry.name}: ${stateLabel[health.state]}`}
                    className={cn(
                      FOCUS_RING,
                      "card-hover group flex w-full min-w-0 flex-col gap-1 overflow-hidden rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-2 text-left",
                    )}
                  >
                    <div className="flex w-full min-w-0 items-center gap-1.5">
                      <span
                        className="h-2 w-2 shrink-0 rounded-full"
                        style={{ backgroundColor: tone.fg }}
                        aria-hidden="true"
                      />
                      <span
                        className="min-w-0 flex-1 truncate font-mono text-[11.5px] font-semibold text-[var(--fg-primary)]"
                        title={entry.name}
                      >
                        {entry.name}
                      </span>
                      <span
                        className="shrink-0 rounded px-1.5 py-0.5 font-mono text-[9.5px] font-semibold uppercase @max-[15rem]:hidden"
                        style={{ background: tone.bg, color: tone.fg }}
                      >
                        {stateLabel[health.state]}
                      </span>
                      <span
                        className="shrink-0 font-mono text-[10.5px] tabular-nums"
                        style={{
                          color:
                            health.latencyMs !== null && health.latencyMs > SLOW_PROBE_MS
                              ? "var(--status-warning)"
                              : "var(--fg-secondary)",
                        }}
                      >
                        {formatMs(health.latencyMs)}
                      </span>
                      <ArrowUpRight
                        className="h-3 w-3 shrink-0 text-[var(--fg-muted)] opacity-0 group-hover:opacity-100 group-focus-visible:opacity-100 @max-[15rem]:hidden"
                        aria-hidden="true"
                      />
                    </div>
                    <div className="flex w-full min-w-0 flex-col gap-0.5 font-mono text-[10px] text-[var(--fg-secondary)] @xs:flex-row @xs:flex-wrap @xs:gap-x-3">
                      <span className="max-w-full truncate" title={liveText}>
                        {liveText}
                      </span>
                      <span className="max-w-full truncate" title={readyText}>
                        {readyText}
                      </span>
                      {entry.version && (
                        <span className="max-w-full truncate text-[var(--fg-muted)]">
                          v{entry.version}
                        </span>
                      )}
                    </div>
                    {reasonsText && (
                      <div
                        className="w-full truncate text-[10px] text-[var(--fg-muted)]"
                        title={reasonsText}
                      >
                        {reasonsText}
                      </div>
                    )}
                  </button>
                </li>
              );
            })}
          </ul>
        )}
      </ScrollArea>
    </section>
  );
}

export interface RecentActivityPanelProps {
  recentAlerts: readonly AlertRow[];
  recentFlows: readonly ProcessTrace[];
  onInspectAlert: (entryId: number) => void;
  onSelectTrace: (requestId: string) => void;
}

export function RecentActivityPanel({
  recentAlerts,
  recentFlows,
  onInspectAlert,
  onSelectTrace,
}: RecentActivityPanelProps) {
  const { t } = useI18n();
  const o = t.overview;

  return (
    <section className="flex h-full min-h-0 flex-col" aria-label={o.activityTitle}>
      <PanelHeader
        icon={<Activity className="h-3.5 w-3.5 text-[var(--accent)]" aria-hidden="true" />}
        title={o.activityTitle}
        meta={`${recentAlerts.length} · ${recentFlows.length}`}
      />

      <ScrollArea
        className="flex-1"
        viewportClassName="grid grid-cols-1 content-start gap-3 p-2 @3xl:grid-cols-2"
      >
        <div className="flex min-w-0 flex-col gap-1">
          <h4 className="px-1 font-mono text-[10px] uppercase tracking-wider text-[var(--fg-muted)]">
            {o.recentWarnings}
          </h4>
          {recentAlerts.length === 0 ? (
            <EmptyNote>{o.noAlerts}</EmptyNote>
          ) : (
            <ul className="flex flex-col gap-1">
              {recentAlerts.slice(0, 8).map((row) => {
                const isErr = row.level === "ERROR";
                return (
                  <li key={row.id} className="enter-rise">
                    <button
                      type="button"
                      onClick={() => onInspectAlert(row.id)}
                      className={cn(
                        FOCUS_RING,
                        "card-hover flex w-full min-w-0 flex-col gap-0.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 text-left",
                      )}
                    >
                      <div className="flex items-center gap-2">
                        <span
                          className="shrink-0 rounded px-1.5 py-0.5 font-mono text-[9.5px] font-bold"
                          style={{
                            background: isErr
                              ? "var(--status-danger-bg)"
                              : "var(--status-warning-bg)",
                            color: isErr ? "var(--status-danger)" : "var(--status-warning)",
                          }}
                        >
                          {row.level}
                        </span>
                        <span className="min-w-0 truncate font-mono text-[10px] text-[var(--fg-secondary)]">
                          {row.service}
                        </span>
                        {row.time && (
                          <time className="ml-auto shrink-0 font-mono text-[9.5px] text-[var(--fg-muted)]">
                            {row.time}
                          </time>
                        )}
                      </div>
                      <p
                        className="truncate font-mono text-[11px] text-[var(--fg-primary)]"
                        title={row.message}
                      >
                        {row.message}
                      </p>
                    </button>
                  </li>
                );
              })}
            </ul>
          )}
        </div>

        <div className="flex min-w-0 flex-col gap-1">
          <h4 className="px-1 font-mono text-[10px] uppercase tracking-wider text-[var(--fg-muted)]">
            {o.recentFlows}
          </h4>
          {recentFlows.length === 0 ? (
            <EmptyNote>{o.noFlows}</EmptyNote>
          ) : (
            <ul className="flex flex-col gap-1">
              {recentFlows.slice(0, 8).map((trace) => (
                <li key={trace.request_id}>
                  <button
                    type="button"
                    onClick={() => onSelectTrace(trace.request_id)}
                    className={cn(
                      FOCUS_RING,
                      "card-hover flex w-full min-w-0 items-center justify-between gap-2 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 text-left",
                    )}
                  >
                    <div className="min-w-0">
                      <div className="flex items-center gap-1.5">
                        <span
                          className="truncate font-mono text-[11px] font-semibold text-[var(--accent)]"
                          title={trace.request_id}
                        >
                          {trace.request_id.slice(0, 14)}
                        </span>
                        <span className="shrink-0 rounded bg-[var(--bg-elevated)] px-1.5 py-0.5 font-mono text-[9.5px] text-[var(--fg-secondary)]">
                          {trace.flow_kind}
                        </span>
                      </div>
                      <div className="mt-0.5 truncate font-mono text-[10px] text-[var(--fg-muted)]">
                        {trace.hops.length} {o.hops} · {trace.outcome ?? trace.status}
                      </div>
                    </div>
                    <span className="shrink-0 font-mono text-[11px] font-semibold text-[var(--fg-primary)]">
                      {formatMs(trace.total_duration_ms)}
                    </span>
                  </button>
                </li>
              ))}
            </ul>
          )}
        </div>
      </ScrollArea>
    </section>
  );
}
