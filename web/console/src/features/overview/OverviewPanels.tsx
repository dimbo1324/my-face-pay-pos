import { Activity, ArrowUpRight, Server } from "lucide-react";
import type { LogEntry, ProcessTrace, ServiceHealthEntry } from "@/api/types";

function formatShortTime(ts: string): string {
  const d = new Date(ts);
  if (Number.isNaN(d.getTime())) return ts.slice(11, 19) || ts;
  return d.toISOString().slice(11, 19);
}

export interface ServiceHealthMatrixPanelProps {
  serviceRows: readonly ServiceHealthEntry[];
  healthyServices: number;
  totalServices: number;
  onSelectService: (service: string) => void;
}

export function ServiceHealthMatrixPanel({
  serviceRows,
  healthyServices,
  totalServices,
  onSelectService,
}: ServiceHealthMatrixPanelProps) {
  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="flex items-center justify-between border-b border-[var(--border-subtle)] px-3 py-2">
        <div className="flex items-center gap-2">
          <Server className="h-3.5 w-3.5 text-[var(--accent)]" />
          <span className="text-[12px] font-semibold text-[var(--fg-primary)]">
            Service Health Matrix
          </span>
        </div>
        <span className="font-mono text-[10.5px] text-[var(--fg-muted)]">
          {healthyServices}/{totalServices} UP
        </span>
      </div>

      <div className="scroll-box min-h-0 flex-1 overflow-y-auto p-2">
        {serviceRows.length === 0 ? (
          <div className="flex h-full items-center justify-center text-[12px] text-[var(--fg-muted)]">
            Awaiting service health telemetry...
          </div>
        ) : (
          <div className="grid grid-cols-1 gap-1.5 sm:grid-cols-2">
            {serviceRows.map((svc) => (
              <button
                key={svc.name}
                type="button"
                onClick={() => onSelectService(svc.name)}
                className="group flex items-center justify-between gap-2 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-2 text-left transition-colors hover:border-[var(--accent-border)] hover:bg-[var(--bg-hover)]"
              >
                <div className="min-w-0">
                  <div className="flex items-center gap-1.5">
                    <span
                      className="h-2 w-2 shrink-0 rounded-full"
                      style={{
                        backgroundColor: svc.healthy
                          ? "var(--status-success)"
                          : svc.live
                            ? "var(--status-warning)"
                            : "var(--status-danger)",
                      }}
                    />
                    <span className="truncate font-mono text-[11.5px] font-semibold text-[var(--fg-primary)]">
                      {svc.name}
                    </span>
                  </div>
                  <div className="mt-1 flex flex-wrap items-center gap-1.5 font-mono text-[9.5px]">
                    <span
                      className="rounded px-1 py-0.5"
                      style={{
                        background: svc.live
                          ? "var(--status-success-bg)"
                          : "var(--status-danger-bg)",
                        color: svc.live ? "var(--status-success)" : "var(--status-danger)",
                      }}
                    >
                      live:{svc.live ? "ok" : "no"}
                    </span>
                    <span
                      className="rounded px-1 py-0.5"
                      style={{
                        background: svc.ready
                          ? "var(--status-success-bg)"
                          : "var(--status-warning-bg)",
                        color: svc.ready ? "var(--status-success)" : "var(--status-warning)",
                      }}
                    >
                      ready:{svc.ready ? "ok" : "no"}
                    </span>
                    {svc.version && <span className="text-[var(--fg-muted)]">v{svc.version}</span>}
                  </div>
                </div>
                <div className="flex shrink-0 flex-col items-end gap-0.5">
                  <span className="font-mono text-[10.5px] text-[var(--fg-secondary)]">
                    {svc.latencyMs > 0 ? `${Math.round(svc.latencyMs)}ms` : "—"}
                  </span>
                  <ArrowUpRight className="h-3 w-3 text-[var(--fg-muted)] opacity-0 transition-opacity group-hover:opacity-100" />
                </div>
              </button>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}

export interface RecentActivityPanelProps {
  recentAlerts: readonly LogEntry[];
  recentFlows: readonly ProcessTrace[];
  onInspectEntry: (entry: LogEntry) => void;
  onSelectTrace: (requestId: string) => void;
}

export function RecentActivityPanel({
  recentAlerts,
  recentFlows,
  onInspectEntry,
  onSelectTrace,
}: RecentActivityPanelProps) {
  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="flex items-center justify-between border-b border-[var(--border-subtle)] px-3 py-2">
        <div className="flex items-center gap-2">
          <Activity className="h-3.5 w-3.5 text-[var(--accent)]" />
          <span className="text-[12px] font-semibold text-[var(--fg-primary)]">
            Recent Alerts &amp; Flows
          </span>
        </div>
        <span className="font-mono text-[10.5px] text-[var(--fg-muted)]">
          {recentAlerts.length} alerts · {recentFlows.length} flows
        </span>
      </div>

      <div className="scroll-box grid min-h-0 flex-1 grid-cols-1 gap-2 overflow-y-auto p-2 lg:grid-cols-2">
        <div className="flex flex-col gap-1">
          <div className="px-1 font-mono text-[10px] uppercase tracking-wider text-[var(--fg-muted)]">
            Recent Warnings &amp; Errors
          </div>
          {recentAlerts.length === 0 ? (
            <div className="rounded-lg border border-dashed border-[var(--border-subtle)] p-3 text-center text-[11px] text-[var(--fg-muted)]">
              No WARN / ERROR entries
            </div>
          ) : (
            recentAlerts.slice(0, 8).map((entry) => {
              const isErr = entry.level.toUpperCase() === "ERROR";
              return (
                <button
                  key={entry.id}
                  type="button"
                  onClick={() => onInspectEntry(entry)}
                  className="flex flex-col gap-0.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 text-left transition-colors hover:border-[var(--accent-border)]"
                >
                  <div className="flex items-center justify-between gap-2">
                    <span
                      className="rounded px-1.5 py-0.5 font-mono text-[9.5px] font-bold"
                      style={{
                        background: isErr ? "var(--status-danger-bg)" : "var(--status-warning-bg)",
                        color: isErr ? "var(--status-danger)" : "var(--status-warning)",
                      }}
                    >
                      {entry.level}
                    </span>
                    <span className="truncate font-mono text-[10px] text-[var(--fg-secondary)]">
                      {entry.service}
                    </span>
                    <span className="ml-auto font-mono text-[9.5px] text-[var(--fg-muted)]">
                      {formatShortTime(entry.timestamp)}
                    </span>
                  </div>
                  <p className="truncate font-mono text-[11px] text-[var(--fg-primary)]">
                    {entry.message}
                  </p>
                </button>
              );
            })
          )}
        </div>

        <div className="flex flex-col gap-1">
          <div className="px-1 font-mono text-[10px] uppercase tracking-wider text-[var(--fg-muted)]">
            Recent Correlated Flows
          </div>
          {recentFlows.length === 0 ? (
            <div className="rounded-lg border border-dashed border-[var(--border-subtle)] p-3 text-center text-[11px] text-[var(--fg-muted)]">
              No correlated traces yet — run Quick Simulate
            </div>
          ) : (
            recentFlows.slice(0, 8).map((trace) => (
              <button
                key={trace.request_id}
                type="button"
                onClick={() => onSelectTrace(trace.request_id)}
                className="flex items-center justify-between gap-2 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 text-left transition-colors hover:border-[var(--accent-border)]"
              >
                <div className="min-w-0">
                  <div className="flex items-center gap-1.5">
                    <span className="font-mono text-[11px] font-semibold text-[var(--accent)]">
                      {trace.request_id.slice(0, 14)}
                    </span>
                    <span className="rounded bg-[var(--bg-elevated)] px-1.5 py-0.5 font-mono text-[9.5px] text-[var(--fg-secondary)]">
                      {trace.flow_kind}
                    </span>
                  </div>
                  <div className="mt-0.5 font-mono text-[10px] text-[var(--fg-muted)]">
                    {trace.hops.length} hops · {trace.outcome ?? trace.status}
                  </div>
                </div>
                <span className="shrink-0 font-mono text-[11px] font-semibold text-[var(--fg-primary)]">
                  {trace.total_duration_ms}ms
                </span>
              </button>
            ))
          )}
        </div>
      </div>
    </div>
  );
}
