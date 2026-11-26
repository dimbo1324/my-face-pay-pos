import { Download, GitBranch, Play, Radio, Search } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { consoleApi } from "@/api/client";
import type { LogEntry, ProcessTrace } from "@/api/types";
import { SplitPaneCurtain } from "@/components/shell/SplitPaneCurtain";
import { cn } from "@/shared/lib/cn";
import { useConsoleStore } from "@/store/useConsoleStore";

function statusColor(status: string): string {
  const s = status.toLowerCase();
  if (s === "ok" || s === "completed" || s === "matched" || s === "approved" || s === "healthy") {
    return "var(--status-success)";
  }
  if (s === "warn" || s === "warning" || s === "degraded" || s === "declined") {
    return "var(--status-warning)";
  }
  if (s === "error" || s === "failed" || s === "blocked" || s === "spoof") {
    return "var(--status-danger)";
  }
  return "var(--status-info)";
}

export interface TracesWaterfallViewProps {
  onOpenInLogs: (requestId: string) => void;
}

export function TracesWaterfallView({ onOpenInLogs }: TracesWaterfallViewProps) {
  const traces = useConsoleStore((s) => s.traces);
  const entries = useConsoleStore((s) => s.entries);
  const selectedTraceId = useConsoleStore((s) => s.selectedTraceId);
  const setSelectedTraceId = useConsoleStore((s) => s.setSelectedTraceId);
  const replayTraceInPipeline = useConsoleStore((s) => s.replayTraceInPipeline);
  const openServiceInLogs = useConsoleStore((s) => s.openServiceInLogs);
  const setInspectedEntry = useConsoleStore((s) => s.setInspectedEntry);

  const [query, setQuery] = useState("");
  const [detailEntries, setDetailEntries] = useState<LogEntry[]>([]);
  const [loadingDetail, setLoadingDetail] = useState(false);

  const filteredTraces = useMemo(() => {
    const q = query.trim().toLowerCase();
    const list = [...traces].reverse();
    if (!q) return list;
    return list.filter(
      (tr) =>
        tr.request_id.toLowerCase().includes(q) ||
        tr.flow_kind.toLowerCase().includes(q) ||
        (tr.outcome ?? "").toLowerCase().includes(q) ||
        tr.hops.some((h) => h.service.toLowerCase().includes(q)),
    );
  }, [query, traces]);

  const activeTrace: ProcessTrace | null = useMemo(() => {
    if (selectedTraceId) {
      const found = traces.find((tr) => tr.request_id === selectedTraceId);
      if (found) return found;
    }
    return filteredTraces[0] ?? null;
  }, [filteredTraces, selectedTraceId, traces]);

  // Lazily load correlated entries from /api/v1/traces/{request_id}
  useEffect(() => {
    if (!activeTrace) {
      setDetailEntries([]);
      return;
    }
    const localMatches = entries.filter((e) => e.request_id === activeTrace.request_id);
    setDetailEntries(localMatches);

    const controller = new AbortController();
    setLoadingDetail(true);
    void consoleApi
      .getTraceDetail(activeTrace.request_id, controller.signal)
      .then((res) => {
        if (res.entries.length > 0) {
          setDetailEntries(res.entries);
        }
      })
      .catch(() => {
        // Keep locally correlated entries if detail endpoint is unavailable.
      })
      .finally(() => setLoadingDetail(false));

    return () => controller.abort();
  }, [activeTrace, entries]);

  const totalSpanMs = useMemo(() => {
    if (!activeTrace) return 1;
    const sumHops = activeTrace.hops.reduce((acc, h) => acc + Math.max(1, h.duration_ms ?? 5), 0);
    return Math.max(1, activeTrace.total_duration_ms, sumHops);
  }, [activeTrace]);

  return (
    <div className="h-full min-h-0 flex-1">
      <SplitPaneCurtain
        storageKey="facepay.traces.split"
        initialRatio={34}
        firstLabel="Traces"
        secondLabel="Waterfall"
        first={
          <div className="flex h-full min-h-0 flex-col">
            <div className="flex items-center gap-2 border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-2">
              <Search className="h-3.5 w-3.5 text-[var(--fg-muted)]" />
              <input
                type="text"
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder="Search trace ID, flow, service..."
                className="w-full bg-transparent font-mono text-[11.5px] text-[var(--fg-primary)] outline-none placeholder:text-[var(--fg-muted)]"
              />
              <span className="font-mono text-[10px] text-[var(--fg-muted)]">
                {filteredTraces.length}
              </span>
            </div>

            <div className="scroll-box min-h-0 flex-1 overflow-y-auto p-2">
              {filteredTraces.length === 0 ? (
                <div className="p-6 text-center text-[12px] text-[var(--fg-muted)]">
                  No traces recorded yet.
                </div>
              ) : (
                <div className="flex flex-col gap-1.5">
                  {filteredTraces.map((tr) => {
                    const selected = activeTrace?.request_id === tr.request_id;
                    const services = Array.from(new Set(tr.hops.map((h) => h.service))).slice(0, 4);
                    return (
                      <button
                        key={tr.request_id}
                        type="button"
                        onClick={() => setSelectedTraceId(tr.request_id)}
                        className={cn(
                          "flex flex-col gap-1 rounded-lg border p-2.5 text-left transition-colors",
                          selected
                            ? "border-[var(--accent-border)] bg-[var(--accent-soft)]"
                            : "border-[var(--border-subtle)] bg-[var(--bg-surface)] hover:border-[var(--border-default)]",
                        )}
                      >
                        <div className="flex items-center justify-between gap-2">
                          <span className="truncate font-mono text-[11.5px] font-bold text-[var(--fg-primary)]">
                            {tr.request_id}
                          </span>
                          <span className="shrink-0 font-mono text-[10.5px] font-semibold text-[var(--accent)]">
                            {tr.total_duration_ms}ms
                          </span>
                        </div>
                        <div className="flex items-center gap-1.5 font-mono text-[10px]">
                          <span className="rounded bg-[var(--bg-elevated)] px-1.5 py-0.5 text-[var(--fg-secondary)]">
                            {tr.flow_kind}
                          </span>
                          <span
                            className="rounded px-1.5 py-0.5 font-semibold"
                            style={{ color: statusColor(tr.outcome ?? tr.status) }}
                          >
                            {tr.outcome ?? tr.status}
                          </span>
                          <span className="ml-auto text-[var(--fg-muted)]">
                            {tr.hops.length} hops
                          </span>
                        </div>
                        <div className="flex flex-wrap gap-1">
                          {services.map((svc) => (
                            <span
                              key={svc}
                              className="rounded border border-[var(--border-subtle)] bg-[var(--bg-card)] px-1.5 py-0.5 font-mono text-[9.5px] text-[var(--fg-muted)]"
                            >
                              {svc}
                            </span>
                          ))}
                        </div>
                      </button>
                    );
                  })}
                </div>
              )}
            </div>
          </div>
        }
        second={
          activeTrace ? (
            <div className="flex h-full min-h-0 flex-col">
              {/* Trace Summary Header */}
              <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3.5 py-2.5">
                <div className="min-w-0">
                  <div className="flex items-center gap-2">
                    <GitBranch className="h-3.5 w-3.5 text-[var(--accent)]" />
                    <span className="font-mono text-[12.5px] font-bold text-[var(--fg-primary)]">
                      {activeTrace.request_id}
                    </span>
                    <span className="rounded bg-[var(--bg-elevated)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--fg-secondary)]">
                      {activeTrace.flow_kind}
                    </span>
                    <span
                      className="font-mono text-[10.5px] font-bold"
                      style={{ color: statusColor(activeTrace.outcome ?? activeTrace.status) }}
                    >
                      {activeTrace.outcome ?? activeTrace.status}
                    </span>
                  </div>
                  <div className="mt-0.5 font-mono text-[10px] text-[var(--fg-muted)]">
                    Total: {activeTrace.total_duration_ms}ms · {activeTrace.hops.length} hops ·
                    Started {activeTrace.started_at}
                  </div>
                </div>

                <div className="flex flex-wrap items-center gap-1.5">
                  <button
                    type="button"
                    onClick={() => replayTraceInPipeline(activeTrace.request_id)}
                    className="inline-flex h-7 items-center gap-1 rounded-lg px-2.5 text-[11px] font-semibold"
                    style={{ background: "var(--accent)", color: "var(--accent-on)" }}
                  >
                    <Play className="h-3 w-3" />
                    <span>Replay in Pipeline</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => onOpenInLogs(activeTrace.request_id)}
                    className="inline-flex h-7 items-center gap-1 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-card)] px-2.5 text-[11px] text-[var(--fg-secondary)] hover:border-[var(--accent-border)] hover:text-[var(--fg-primary)]"
                  >
                    <Radio className="h-3 w-3" />
                    <span>Open in Logs</span>
                  </button>
                  <button
                    type="button"
                    onClick={() =>
                      window.open(
                        consoleApi.buildExportUrl({
                          request_id: activeTrace.request_id,
                          format: "jsonl",
                        }),
                        "_blank",
                        "noopener,noreferrer",
                      )
                    }
                    className="inline-flex h-7 items-center gap-1 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-card)] px-2.5 text-[11px] text-[var(--fg-secondary)] hover:border-[var(--accent-border)] hover:text-[var(--fg-primary)]"
                  >
                    <Download className="h-3 w-3" />
                    <span>Export JSONL</span>
                  </button>
                </div>
              </div>

              <div className="scroll-box flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto p-3.5">
                {/* Proportional Waterfall Timeline */}
                <section>
                  <h3 className="mb-2 font-mono text-[10.5px] font-semibold uppercase tracking-wider text-[var(--fg-muted)]">
                    Proportional Waterfall Timeline
                  </h3>
                  <div className="flex flex-col gap-1.5">
                    {activeTrace.hops.map((hop, idx) => {
                      const priorMs = activeTrace.hops
                        .slice(0, idx)
                        .reduce((acc, h) => acc + Math.max(2, h.duration_ms ?? 5), 0);
                      const hopMs = Math.max(2, hop.duration_ms ?? 5);
                      const leftPct = Math.min(92, (priorMs / totalSpanMs) * 100);
                      const widthPct = Math.max(
                        4,
                        Math.min(100 - leftPct, (hopMs / totalSpanMs) * 100),
                      );
                      const barColor = statusColor(hop.status);

                      return (
                        <button
                          key={`${hop.node}-${hop.service}-${hop.operation}-${hop.started_at}-${priorMs}`}
                          type="button"
                          onClick={() => openServiceInLogs(hop.service)}
                          className="group grid grid-cols-12 items-center gap-2 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 text-left transition-colors hover:border-[var(--accent-border)]"
                        >
                          <div className="col-span-4 min-w-0">
                            <div className="truncate font-mono text-[11px] font-semibold text-[var(--fg-primary)]">
                              {hop.service}
                            </div>
                            <div className="truncate font-mono text-[9.5px] text-[var(--fg-muted)]">
                              {hop.operation}
                            </div>
                          </div>
                          <div className="col-span-6 relative h-4 rounded bg-[var(--bg-pane)]">
                            <div
                              className="absolute top-0.5 bottom-0.5 rounded"
                              style={{
                                left: `${leftPct}%`,
                                width: `${widthPct}%`,
                                backgroundColor: barColor,
                              }}
                            />
                          </div>
                          <div className="col-span-2 text-right font-mono text-[10.5px] text-[var(--fg-secondary)]">
                            {hop.duration_ms !== null ? `${hop.duration_ms}ms` : "—"}
                          </div>
                        </button>
                      );
                    })}
                  </div>
                </section>

                {/* Correlated Logs */}
                <section>
                  <div className="mb-2 flex items-center justify-between">
                    <h3 className="font-mono text-[10.5px] font-semibold uppercase tracking-wider text-[var(--fg-muted)]">
                      Correlated Logs ({detailEntries.length})
                    </h3>
                    {loadingDetail && (
                      <span className="font-mono text-[10px] text-[var(--fg-muted)]">
                        Loading...
                      </span>
                    )}
                  </div>
                  <div className="flex flex-col gap-1">
                    {detailEntries.map((entry) => (
                      <button
                        key={entry.id}
                        type="button"
                        onClick={() => setInspectedEntry(entry)}
                        className="flex items-center gap-2 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 text-left font-mono text-[11px] hover:border-[var(--accent-border)]"
                      >
                        <span className="shrink-0 font-bold text-[var(--accent)]">
                          {entry.level}
                        </span>
                        <span className="shrink-0 text-[var(--fg-secondary)]">{entry.service}</span>
                        <span className="min-w-0 flex-1 truncate text-[var(--fg-primary)]">
                          {entry.message}
                        </span>
                        {entry.duration_ms !== null && (
                          <span className="shrink-0 text-[10px] text-[var(--fg-muted)]">
                            {entry.duration_ms}ms
                          </span>
                        )}
                      </button>
                    ))}
                  </div>
                </section>
              </div>
            </div>
          ) : (
            <div className="flex h-full items-center justify-center text-[12.5px] text-[var(--fg-muted)]">
              Select a trace to inspect its waterfall timeline
            </div>
          )
        }
      />
    </div>
  );
}
