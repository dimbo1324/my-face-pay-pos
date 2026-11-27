import { AlertTriangle, Download, GitBranch, Play, Radio, Search } from "lucide-react";
import { useEffect, useId, useMemo, useRef, useState } from "react";
import { consoleApi } from "@/api/client";
import type { LogEntry, ProcessTrace } from "@/api/types";
import { ScrollArea } from "@/components/scroll/ScrollArea";
import { SplitPaneCurtain } from "@/components/shell/SplitPaneCurtain";
import { useI18n } from "@/i18n/useI18n";
import { cn } from "@/shared/lib/cn";
import { FOCUS_RING, TOOLBAR_BUTTON, TOOLBAR_BUTTON_IDLE } from "@/shared/lib/controls";
import { useConsoleStore } from "@/store/useConsoleStore";
import { computeWaterfall, filterTraces, traceStatusColor } from "./traceWaterfall";

export interface TracesWaterfallViewProps {
  onOpenInLogs: (requestId: string) => void;
}

interface DetailState {
  requestId: string | null;
  entries: LogEntry[] | null;
  loading: boolean;
  failed: boolean;
}

const IDLE_DETAIL: DetailState = { requestId: null, entries: null, loading: false, failed: false };

export function TracesWaterfallView({ onOpenInLogs }: TracesWaterfallViewProps) {
  const { t } = useI18n();
  const traces = useConsoleStore((s) => s.traces);
  const tracesError = useConsoleStore((s) => s.tracesError);
  const entries = useConsoleStore((s) => s.entries);
  const selectedTraceId = useConsoleStore((s) => s.selectedTraceId);
  const setSelectedTraceId = useConsoleStore((s) => s.setSelectedTraceId);
  const replayTraceInPipeline = useConsoleStore((s) => s.replayTraceInPipeline);
  const openServiceInLogs = useConsoleStore((s) => s.openServiceInLogs);
  const setInspectedEntry = useConsoleStore((s) => s.setInspectedEntry);

  const searchId = useId();
  const listRef = useRef<HTMLDivElement | null>(null);
  const [query, setQuery] = useState("");
  const [detail, setDetail] = useState<DetailState>(IDLE_DETAIL);

  const filteredTraces = useMemo(() => filterTraces(traces, query), [query, traces]);

  const activeTrace: ProcessTrace | null = useMemo(() => {
    if (selectedTraceId) {
      const found = traces.find((tr) => tr.request_id === selectedTraceId);
      if (found) return found;
    }
    return filteredTraces[0] ?? null;
  }, [filteredTraces, selectedTraceId, traces]);

  const activeRequestId = activeTrace?.request_id ?? null;

  useEffect(() => {
    if (!activeRequestId) {
      setDetail(IDLE_DETAIL);
      return;
    }
    const controller = new AbortController();
    setDetail({ requestId: activeRequestId, entries: null, loading: true, failed: false });
    void consoleApi
      .getTraceDetail(activeRequestId, controller.signal)
      .then((res) => {
        setDetail({
          requestId: activeRequestId,
          entries: res.entries,
          loading: false,
          failed: false,
        });
      })
      .catch(() => {
        if (controller.signal.aborted) return;
        setDetail({ requestId: activeRequestId, entries: null, loading: false, failed: true });
      });
    return () => controller.abort();
  }, [activeRequestId]);

  const localEntries = useMemo(
    () => (activeRequestId ? entries.filter((e) => e.request_id === activeRequestId) : []),
    [activeRequestId, entries],
  );

  const correlated =
    detail.requestId === activeRequestId && detail.entries && detail.entries.length > 0
      ? detail.entries
      : localEntries;

  const waterfall = useMemo(
    () => (activeTrace ? computeWaterfall(activeTrace) : null),
    [activeTrace],
  );

  const selectByOffset = (offset: number) => {
    if (filteredTraces.length === 0) return;
    const current = filteredTraces.findIndex((tr) => tr.request_id === activeRequestId);
    const nextIndex =
      offset === Number.NEGATIVE_INFINITY
        ? 0
        : offset === Number.POSITIVE_INFINITY
          ? filteredTraces.length - 1
          : Math.min(filteredTraces.length - 1, Math.max(0, current + offset));
    const next = filteredTraces[nextIndex];
    if (!next) return;
    setSelectedTraceId(next.request_id);
    window.requestAnimationFrame(() => {
      listRef.current
        ?.querySelector<HTMLElement>(`[data-trace-id="${CSS.escape(next.request_id)}"]`)
        ?.focus();
    });
  };

  const onListKeyDown = (event: React.KeyboardEvent<HTMLDivElement>) => {
    const offsets: Record<string, number> = {
      ArrowDown: 1,
      ArrowUp: -1,
      Home: Number.NEGATIVE_INFINITY,
      End: Number.POSITIVE_INFINITY,
    };
    const offset = offsets[event.key];
    if (offset === undefined) return;
    event.preventDefault();
    selectByOffset(offset);
  };

  const listEmptyMessage =
    traces.length === 0
      ? t.logs.tracesEmpty
      : filteredTraces.length === 0
        ? t.logs.tracesNoMatch
        : null;

  const list = (
    <div className="flex h-full min-h-0 flex-col">
      <div className="flex items-center gap-2 border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-2">
        <Search className="h-3.5 w-3.5 shrink-0 text-[var(--fg-muted)]" aria-hidden="true" />
        <label htmlFor={searchId} className="sr-only">
          {t.logs.tracesSearch}
        </label>
        <input
          id={searchId}
          type="search"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder={t.logs.tracesSearch}
          className={cn(
            "h-6 w-full rounded bg-transparent px-1 font-mono text-[11.5px] text-[var(--fg-primary)] placeholder:text-[var(--fg-muted)]",
            FOCUS_RING,
          )}
        />
        <span className="font-mono text-[10px] text-[var(--fg-muted)] tabular-nums">
          {filteredTraces.length}
        </span>
      </div>

      {tracesError && (
        <p
          role="alert"
          className="flex items-center gap-1.5 border-b border-[var(--status-danger-border)] bg-[var(--status-danger-bg)] px-2.5 py-1 font-mono text-[10.5px] text-[var(--status-danger)]"
        >
          <AlertTriangle className="h-3 w-3 shrink-0" aria-hidden="true" />
          <span className="truncate">
            {t.logs.tracesError}: {tracesError}
          </span>
        </p>
      )}

      <ScrollArea className="flex-1" viewportClassName="p-2">
        {listEmptyMessage ? (
          <p className="p-6 text-center text-[12px] text-[var(--fg-muted)]">{listEmptyMessage}</p>
        ) : (
          <div
            ref={listRef}
            role="listbox"
            aria-label={t.logs.tracesListLabel}
            onKeyDown={onListKeyDown}
            className="flex flex-col gap-1.5"
          >
            {filteredTraces.map((tr) => {
              const selected = activeRequestId === tr.request_id;
              const services = Array.from(new Set(tr.hops.map((h) => h.service))).slice(0, 4);
              const state = tr.outcome ?? tr.status;
              return (
                <div
                  key={tr.request_id}
                  role="option"
                  aria-selected={selected}
                  tabIndex={selected ? 0 : -1}
                  data-trace-id={tr.request_id}
                  onClick={() => setSelectedTraceId(tr.request_id)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      setSelectedTraceId(tr.request_id);
                    }
                  }}
                  className={cn(
                    "flex cursor-pointer flex-col gap-1 rounded-lg border p-2.5 text-left transition-colors",
                    FOCUS_RING,
                    selected
                      ? "border-[var(--accent-border)] bg-[var(--accent-soft)]"
                      : "border-[var(--border-subtle)] bg-[var(--bg-surface)] hover:border-[var(--border-default)]",
                  )}
                >
                  <div className="flex items-center justify-between gap-2">
                    <span className="truncate font-mono text-[11.5px] font-bold text-[var(--fg-primary)]">
                      {tr.request_id}
                    </span>
                    <span className="shrink-0 font-mono text-[10.5px] font-semibold text-[var(--accent)] tabular-nums">
                      {tr.total_duration_ms}ms
                    </span>
                  </div>
                  <div className="flex items-center gap-1.5 font-mono text-[10px]">
                    <span className="rounded bg-[var(--bg-elevated)] px-1.5 py-0.5 text-[var(--fg-secondary)]">
                      {tr.flow_kind}
                    </span>
                    <span className="font-semibold" style={{ color: traceStatusColor(state) }}>
                      {state}
                    </span>
                    <span className="ml-auto text-[var(--fg-muted)]">
                      {tr.hops.length} {t.logs.hops}
                    </span>
                  </div>
                  {services.length > 0 && (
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
                  )}
                </div>
              );
            })}
          </div>
        )}
      </ScrollArea>
    </div>
  );

  const detailPane =
    activeTrace && waterfall ? (
      <div key={activeTrace.request_id} className="enter-fade flex h-full min-h-0 flex-col">
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3.5 py-2.5">
          <div className="min-w-0">
            <div className="flex min-w-0 items-center gap-2">
              <GitBranch className="h-3.5 w-3.5 shrink-0 text-[var(--accent)]" aria-hidden="true" />
              <span className="truncate font-mono text-[12.5px] font-bold text-[var(--fg-primary)]">
                {activeTrace.request_id}
              </span>
              <span className="rounded bg-[var(--bg-elevated)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--fg-secondary)]">
                {activeTrace.flow_kind}
              </span>
              <span
                className="font-mono text-[10.5px] font-bold"
                style={{ color: traceStatusColor(activeTrace.outcome ?? activeTrace.status) }}
              >
                {activeTrace.outcome ?? activeTrace.status}
              </span>
            </div>
            <div className="mt-0.5 font-mono text-[10px] text-[var(--fg-muted)]">
              {t.logs.total}: {activeTrace.total_duration_ms}ms · {activeTrace.hops.length}{" "}
              {t.logs.hops} · {t.logs.started}{" "}
              <time dateTime={activeTrace.started_at}>{activeTrace.started_at}</time>
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-1.5">
            <button
              type="button"
              onClick={() => replayTraceInPipeline(activeTrace.request_id)}
              className={cn(TOOLBAR_BUTTON, FOCUS_RING, "border-transparent font-semibold")}
              style={{ background: "var(--accent)", color: "var(--accent-on)" }}
            >
              <Play className="h-3 w-3" aria-hidden="true" />
              <span>{t.logs.replayInPipeline}</span>
            </button>
            <button
              type="button"
              onClick={() => onOpenInLogs(activeTrace.request_id)}
              className={cn(TOOLBAR_BUTTON, TOOLBAR_BUTTON_IDLE, FOCUS_RING)}
            >
              <Radio className="h-3 w-3" aria-hidden="true" />
              <span>{t.logs.openInLogs}</span>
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
              className={cn(TOOLBAR_BUTTON, TOOLBAR_BUTTON_IDLE, FOCUS_RING)}
            >
              <Download className="h-3 w-3" aria-hidden="true" />
              <span>{t.logs.exportJsonl}</span>
            </button>
          </div>
        </div>

        <ScrollArea className="flex-1" viewportClassName="flex flex-col gap-4 p-3.5">
          <section aria-label={t.logs.waterfallLabel}>
            <h3 className="mb-2 font-mono text-[10.5px] font-semibold uppercase tracking-wider text-[var(--fg-muted)]">
              {t.logs.waterfallTitle} · {Math.round(waterfall.spanMs)}ms
            </h3>
            {waterfall.rows.length === 0 ? (
              <p className="text-[12px] text-[var(--fg-muted)]">{t.logs.noHops}</p>
            ) : (
              <ol className="flex flex-col gap-1.5">
                {waterfall.rows.map((row) => (
                  <li
                    key={`${row.hop.node}-${row.hop.service}-${row.hop.operation}-${row.offsetMs}`}
                  >
                    <button
                      type="button"
                      title={row.hop.summary}
                      onClick={() => openServiceInLogs(row.hop.service)}
                      className={cn(
                        "grid w-full grid-cols-12 items-center gap-2 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 text-left transition-colors hover:border-[var(--accent-border)]",
                        FOCUS_RING,
                      )}
                    >
                      <div className="col-span-4 min-w-0">
                        <div className="truncate font-mono text-[11px] font-semibold text-[var(--fg-primary)]">
                          {row.hop.service}
                        </div>
                        <div className="truncate font-mono text-[9.5px] text-[var(--fg-muted)]">
                          {row.hop.operation}
                        </div>
                      </div>
                      <div className="relative col-span-6 h-4 rounded bg-[var(--bg-pane)]">
                        <div
                          className={cn(
                            "absolute top-0.5 bottom-0.5 rounded",
                            !row.measured && "opacity-50",
                          )}
                          style={{
                            left: `${row.leftPct}%`,
                            width: `${row.widthPct}%`,
                            backgroundColor: traceStatusColor(row.hop.status),
                          }}
                        />
                      </div>
                      <div className="col-span-2 text-right font-mono text-[10.5px] text-[var(--fg-secondary)] tabular-nums">
                        {row.measured ? `${row.durationMs}ms` : "—"}
                      </div>
                    </button>
                  </li>
                ))}
              </ol>
            )}
          </section>

          <section>
            <div className="mb-2 flex items-center justify-between">
              <h3 className="font-mono text-[10.5px] font-semibold uppercase tracking-wider text-[var(--fg-muted)]">
                {t.logs.correlatedLogs} ({correlated.length})
              </h3>
              {detail.loading && (
                <span className="font-mono text-[10px] text-[var(--fg-muted)]">
                  {t.common.loading}
                </span>
              )}
            </div>
            {detail.failed && (
              <p className="mb-2 font-mono text-[10.5px] text-[var(--status-warning)]">
                {t.logs.detailError}
              </p>
            )}
            <ul className="flex flex-col gap-1">
              {correlated.map((entry) => (
                <li key={entry.id}>
                  <button
                    type="button"
                    onClick={() => setInspectedEntry(entry)}
                    className={cn(
                      "flex w-full items-center gap-2 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 text-left font-mono text-[11px] hover:border-[var(--accent-border)]",
                      FOCUS_RING,
                    )}
                  >
                    <span className="shrink-0 font-bold text-[var(--accent)]">{entry.level}</span>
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
                </li>
              ))}
            </ul>
          </section>
        </ScrollArea>
      </div>
    ) : (
      <div className="flex h-full items-center justify-center p-6 text-center text-[12.5px] text-[var(--fg-muted)]">
        {t.logs.selectTrace}
      </div>
    );

  return (
    <div className="h-full min-h-0 flex-1">
      <SplitPaneCurtain
        storageKey="facepay.traces.split"
        initialRatio={34}
        minFirstPx={260}
        minSecondPx={360}
        firstLabel={t.logs.tracesListLabel}
        secondLabel={t.logs.waterfallTitle}
        first={list}
        second={detailPane}
      />
    </div>
  );
}
