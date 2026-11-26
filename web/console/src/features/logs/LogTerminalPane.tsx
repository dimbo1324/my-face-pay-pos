import { useVirtualizer } from "@tanstack/react-virtual";
import { ArrowDownToLine, Download, Pause, Play, RotateCcw, Search, Star, X } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { consoleApi } from "@/api/client";
import type { LogEntry } from "@/api/types";
import { useI18n } from "@/i18n/useI18n";
import { cn } from "@/shared/lib/cn";
import { filterEntriesForTab, type LogTabState, segmentHighlight } from "@/store/logFilter";
import { useConsoleStore } from "@/store/useConsoleStore";

const CATEGORIES = [
  "all",
  "services",
  "docker",
  "admin",
  "android",
  "xtask",
  "stand",
  "tests",
  "reports",
] as const;

const PIPELINE_SERVICES = [
  "android-pos",
  "gateway",
  "nats",
  "biometric-worker",
  "identity-service",
  "qdrant",
  "postgres",
  "payment-adapter",
  "audit-service",
  "storage",
] as const;

const SEVERITY_OPTIONS = [
  { value: "all", label: "ALL" },
  { value: "ERROR", label: "ERROR" },
  { value: "WARN", label: "WARN+" },
  { value: "INFO", label: "INFO+" },
  { value: "DEBUG", label: "DEBUG+" },
  { value: "TRACE", label: "TRACE+" },
] as const;

function formatLogTime(ts: string): string {
  const d = new Date(ts);
  if (Number.isNaN(d.getTime())) return ts.slice(11, 23) || ts;
  const hh = String(d.getHours()).padStart(2, "0");
  const mm = String(d.getMinutes()).padStart(2, "0");
  const ss = String(d.getSeconds()).padStart(2, "0");
  const ms = String(d.getMilliseconds()).padStart(3, "0");
  return `${hh}:${mm}:${ss}.${ms}`;
}

function severityStyle(level: string): { bar: string; bg: string; fg: string } {
  const up = level.toUpperCase();
  if (up === "ERROR" || up === "FATAL") {
    return {
      bar: "var(--status-danger)",
      bg: "var(--status-danger-bg)",
      fg: "var(--status-danger)",
    };
  }
  if (up === "WARN" || up === "WARNING") {
    return {
      bar: "var(--status-warning)",
      bg: "var(--status-warning-bg)",
      fg: "var(--status-warning)",
    };
  }
  if (up === "INFO") {
    return {
      bar: "var(--status-info)",
      bg: "var(--status-info-bg)",
      fg: "var(--status-info)",
    };
  }
  return {
    bar: "var(--border-strong)",
    bg: "var(--bg-elevated)",
    fg: "var(--fg-muted)",
  };
}

export interface LogTerminalPaneProps {
  tab: LogTabState;
  onSelectTrace?: (requestId: string) => void;
}

export function LogTerminalPane({ tab, onSelectTrace }: LogTerminalPaneProps) {
  const { t } = useI18n();
  const entries = useConsoleStore((s) => s.entries);
  const status = useConsoleStore((s) => s.status);
  const bookmarks = useConsoleStore((s) => s.bookmarks);
  const updateTabFilter = useConsoleStore((s) => s.updateTabFilter);
  const toggleTabPause = useConsoleStore((s) => s.toggleTabPause);
  const toggleBookmark = useConsoleStore((s) => s.toggleBookmark);
  const setInspectedEntry = useConsoleStore((s) => s.setInspectedEntry);
  const openTraceInTraces = useConsoleStore((s) => s.openTraceInTraces);

  const [exportOpen, setExportOpen] = useState(false);
  const scrollRef = useRef<HTMLDivElement | null>(null);

  const serviceOptions = useMemo(() => {
    const set = new Set<string>(PIPELINE_SERVICES);
    for (const s of status?.services ?? []) {
      if (s.service) set.add(s.service);
    }
    return ["all", ...Array.from(set)];
  }, [status?.services]);

  const filtered = useMemo(
    () => filterEntriesForTab(entries, tab, bookmarks),
    [bookmarks, entries, tab],
  );

  const virtualizer = useVirtualizer({
    count: filtered.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => 38,
    overscan: 18,
  });

  useEffect(() => {
    if (tab.autoScroll && !tab.paused && filtered.length > 0) {
      virtualizer.scrollToIndex(filtered.length - 1, { align: "end" });
    }
  }, [filtered.length, tab.autoScroll, tab.paused, virtualizer]);

  const triggerExport = (format: "jsonl" | "json" | "csv" | "log") => {
    setExportOpen(false);
    const url = consoleApi.buildExportUrl({
      category: tab.category,
      service: tab.service,
      min_level: tab.level,
      request_id: tab.requestId || undefined,
      file: tab.file || undefined,
      search: tab.search || undefined,
      format,
    });
    window.open(url, "_blank", "noopener,noreferrer");
  };

  const resetFilters = () => {
    updateTabFilter(tab.id, {
      category: "all",
      service: "all",
      level: "all",
      search: "",
      requestId: "",
      file: "",
      bookmarksOnly: false,
    });
  };

  const handleTraceClick = (requestId: string) => {
    if (onSelectTrace) {
      onSelectTrace(requestId);
    } else {
      openTraceInTraces(requestId);
    }
  };

  return (
    <div className="flex h-full min-h-0 flex-col bg-[var(--bg-pane)]">
      {/* Filter Toolbar */}
      <div className="flex flex-wrap items-center gap-1.5 border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-2">
        <select
          aria-label="Category filter"
          value={tab.category}
          onChange={(e) => updateTabFilter(tab.id, { category: e.target.value })}
          className="h-7 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-input)] px-2 font-mono text-[11px] text-[var(--fg-primary)] outline-none focus:border-[var(--accent-border)]"
        >
          {CATEGORIES.map((cat) => (
            <option key={cat} value={cat}>
              {cat === "all" ? "Cat: All" : cat}
            </option>
          ))}
        </select>

        <select
          aria-label="Service filter"
          value={tab.service}
          onChange={(e) => updateTabFilter(tab.id, { service: e.target.value })}
          className="h-7 max-w-[155px] rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-input)] px-2 font-mono text-[11px] text-[var(--fg-primary)] outline-none focus:border-[var(--accent-border)]"
        >
          {serviceOptions.map((svc) => (
            <option key={svc} value={svc}>
              {svc === "all" ? "Svc: All" : svc}
            </option>
          ))}
        </select>

        <select
          aria-label="Severity filter"
          value={tab.level}
          onChange={(e) => updateTabFilter(tab.id, { level: e.target.value })}
          className="h-7 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-input)] px-2 font-mono text-[11px] text-[var(--fg-primary)] outline-none focus:border-[var(--accent-border)]"
        >
          {SEVERITY_OPTIONS.map((opt) => (
            <option key={opt.value} value={opt.value}>
              {opt.label}
            </option>
          ))}
        </select>

        <div className="relative flex min-w-[160px] flex-1 items-center">
          <Search className="pointer-events-none absolute left-2 h-3.5 w-3.5 text-[var(--fg-muted)]" />
          <input
            type="text"
            value={tab.search}
            onChange={(e) => updateTabFilter(tab.id, { search: e.target.value })}
            placeholder={t.logs.filterPlaceholder}
            className="h-7 w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-input)] pr-6 pl-7 font-mono text-[11px] text-[var(--fg-primary)] outline-none placeholder:text-[var(--fg-muted)] focus:border-[var(--accent-border)]"
          />
          {tab.search && (
            <button
              type="button"
              onClick={() => updateTabFilter(tab.id, { search: "" })}
              className="absolute right-1.5 text-[var(--fg-muted)] hover:text-[var(--fg-primary)]"
              aria-label="Clear search"
            >
              <X className="h-3 w-3" />
            </button>
          )}
        </div>

        <button
          type="button"
          onClick={() => updateTabFilter(tab.id, { bookmarksOnly: !tab.bookmarksOnly })}
          className={cn(
            "inline-flex h-7 items-center gap-1 rounded-lg border px-2 text-[11px] font-medium transition-colors",
            tab.bookmarksOnly
              ? "border-[var(--status-warning-border)] bg-[var(--status-warning-bg)] text-[var(--status-warning)]"
              : "border-[var(--border-subtle)] bg-[var(--bg-card)] text-[var(--fg-secondary)] hover:text-[var(--fg-primary)]",
          )}
          title={t.logs.bookmarksOnly}
        >
          <Star className={cn("h-3 w-3", tab.bookmarksOnly && "fill-current")} />
        </button>

        <button
          type="button"
          onClick={() => toggleTabPause(tab.id)}
          className={cn(
            "inline-flex h-7 items-center gap-1 rounded-lg border px-2 font-mono text-[11px] font-medium transition-colors",
            tab.paused
              ? "border-[var(--status-warning-border)] bg-[var(--status-warning-bg)] text-[var(--status-warning)]"
              : "border-[var(--border-subtle)] bg-[var(--bg-card)] text-[var(--fg-secondary)] hover:text-[var(--fg-primary)]",
          )}
          title={tab.paused ? t.logs.resume : t.logs.pause}
        >
          {tab.paused ? <Play className="h-3 w-3" /> : <Pause className="h-3 w-3" />}
          {tab.paused && tab.bufferedCount > 0 && <span>+{tab.bufferedCount}</span>}
        </button>

        <button
          type="button"
          onClick={() => updateTabFilter(tab.id, { autoScroll: !tab.autoScroll })}
          className={cn(
            "inline-flex h-7 items-center gap-1 rounded-lg border px-2 text-[11px] transition-colors",
            tab.autoScroll
              ? "border-[var(--accent-border)] bg-[var(--accent-soft)] text-[var(--accent)]"
              : "border-[var(--border-subtle)] bg-[var(--bg-card)] text-[var(--fg-muted)] hover:text-[var(--fg-primary)]",
          )}
          title="Auto-scroll"
        >
          <ArrowDownToLine className="h-3 w-3" />
        </button>

        {/* Export Dropdown */}
        <div className="relative">
          <button
            type="button"
            onClick={() => setExportOpen((v) => !v)}
            className="inline-flex h-7 items-center gap-1 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-card)] px-2 text-[11px] text-[var(--fg-secondary)] hover:border-[var(--accent-border)] hover:text-[var(--fg-primary)]"
            title="Export filtered logs"
          >
            <Download className="h-3 w-3" />
          </button>
          {exportOpen && (
            <div className="glass-strong absolute top-8 right-0 z-30 flex min-w-[116px] flex-col rounded-lg border border-[var(--border-default)] p-1 shadow-xl">
              {(["jsonl", "json", "csv", "log"] as const).map((fmt) => (
                <button
                  key={fmt}
                  type="button"
                  onClick={() => triggerExport(fmt)}
                  className="rounded-md px-2.5 py-1 text-left font-mono text-[11px] text-[var(--fg-primary)] hover:bg-[var(--accent-soft)]"
                >
                  Export .{fmt}
                </button>
              ))}
            </div>
          )}
        </div>

        <button
          type="button"
          onClick={resetFilters}
          className="inline-flex h-7 items-center gap-1 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-card)] px-2 text-[11px] text-[var(--fg-muted)] hover:text-[var(--fg-primary)]"
          title={t.logs.clearFilters}
        >
          <RotateCcw className="h-3 w-3" />
        </button>

        <span className="ml-auto font-mono text-[10.5px] text-[var(--fg-muted)]">
          {filtered.length} / {entries.length}
        </span>
      </div>

      {/* Active removable req: and file: chips */}
      {(tab.requestId || tab.file) && (
        <div className="flex flex-wrap items-center gap-1.5 border-b border-[var(--border-subtle)] bg-[var(--bg-card)] px-2.5 py-1">
          {tab.requestId && (
            <span className="inline-flex items-center gap-1 rounded-full border border-[var(--accent-border)] bg-[var(--accent-soft)] px-2 py-0.5 font-mono text-[10.5px] text-[var(--accent)]">
              req:{tab.requestId}
              <button
                type="button"
                onClick={() => updateTabFilter(tab.id, { requestId: "" })}
                aria-label="Remove request filter"
              >
                <X className="h-3 w-3" />
              </button>
            </span>
          )}
          {tab.file && (
            <span className="inline-flex items-center gap-1 rounded-full border border-[var(--status-info-border)] bg-[var(--status-info-bg)] px-2 py-0.5 font-mono text-[10.5px] text-[var(--status-info)]">
              file:{tab.file}
              <button
                type="button"
                onClick={() => updateTabFilter(tab.id, { file: "" })}
                aria-label="Remove file filter"
              >
                <X className="h-3 w-3" />
              </button>
            </span>
          )}
        </div>
      )}

      {/* Virtualized Log List */}
      <div
        ref={scrollRef}
        className="scroll-box min-h-0 flex-1 overflow-y-auto font-mono"
        style={{ fontSize: "var(--term-size)", fontFamily: "var(--font-term)" }}
      >
        {filtered.length === 0 ? (
          <div className="flex h-full items-center justify-center p-6 text-[12.5px] text-[var(--fg-muted)]">
            {t.logs.noEntries}
          </div>
        ) : (
          <div
            style={{
              height: `${virtualizer.getTotalSize()}px`,
              width: "100%",
              position: "relative",
            }}
          >
            {virtualizer.getVirtualItems().map((vRow) => {
              const entry = filtered[vRow.index] as LogEntry | undefined;
              if (!entry) return null;
              const sev = severityStyle(entry.level);
              const isStarred = bookmarks.has(entry.id);
              const rawSegments = segmentHighlight(entry.message, tab.search);
              let segOffset = 0;
              const segments = rawSegments.map((seg) => {
                const start = segOffset;
                segOffset += seg.text.length;
                return { ...seg, start };
              });
              const fields = Object.entries(entry.fields).slice(0, 6);

              return (
                // biome-ignore lint/a11y/useSemanticElements: log row contains nested bookmark and trace buttons
                <div
                  key={entry.id}
                  data-index={vRow.index}
                  ref={virtualizer.measureElement}
                  style={{
                    position: "absolute",
                    top: 0,
                    left: 0,
                    width: "100%",
                    transform: `translateY(${vRow.start}px)`,
                    borderLeft: `3px solid ${sev.bar}`,
                  }}
                  className="group flex cursor-pointer items-start gap-2 border-b border-[var(--border-subtle)] px-2.5 py-1.5 transition-colors hover:bg-[var(--bg-hover)]"
                  onClick={() => setInspectedEntry(entry)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      setInspectedEntry(entry);
                    }
                  }}
                  role="button"
                  tabIndex={0}
                >
                  <button
                    type="button"
                    onClick={(e) => {
                      e.stopPropagation();
                      toggleBookmark(entry.id);
                    }}
                    className={cn(
                      "mt-0.5 shrink-0 transition-colors",
                      isStarred
                        ? "text-[var(--status-warning)]"
                        : "text-[var(--fg-muted)] opacity-35 group-hover:opacity-100",
                    )}
                    aria-label="Toggle bookmark"
                  >
                    <Star className={cn("h-3 w-3", isStarred && "fill-current")} />
                  </button>

                  <span className="shrink-0 text-[11px] text-[var(--fg-muted)]">
                    {formatLogTime(entry.timestamp)}
                  </span>

                  <span
                    className="shrink-0 rounded px-1.5 py-0.5 text-[9.5px] font-bold"
                    style={{ background: sev.bg, color: sev.fg }}
                  >
                    {entry.level.slice(0, 5)}
                  </span>

                  <span className="shrink-0 rounded bg-[var(--bg-surface)] px-1.5 py-0.5 text-[10.5px] font-semibold text-[var(--fg-secondary)]">
                    {entry.service}
                  </span>

                  {entry.request_id && (
                    <button
                      type="button"
                      onClick={(e) => {
                        e.stopPropagation();
                        if (entry.request_id) handleTraceClick(entry.request_id);
                      }}
                      className="shrink-0 rounded border border-[var(--accent-border)] bg-[var(--accent-soft)] px-1.5 py-0.5 text-[10px] font-semibold text-[var(--accent)] hover:underline"
                    >
                      {entry.request_id.slice(0, 12)}
                    </button>
                  )}

                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center gap-1.5 text-[12px] text-[var(--fg-primary)]">
                      <span className="break-words">
                        {segments.map((seg) =>
                          seg.match ? (
                            <mark
                              key={`${entry.id}-s-${seg.start}`}
                              className="rounded bg-[var(--status-warning-bg)] px-0.5 text-[var(--status-warning)]"
                            >
                              {seg.text}
                            </mark>
                          ) : (
                            <span key={`${entry.id}-s-${seg.start}`}>{seg.text}</span>
                          ),
                        )}
                      </span>

                      {entry.simulated && (
                        <span className="rounded bg-[var(--status-info-bg)] px-1 py-0.5 text-[9px] font-bold text-[var(--status-info)]">
                          SIM
                        </span>
                      )}
                      {entry.duration_ms !== null && (
                        <span className="rounded bg-[var(--bg-elevated)] px-1 py-0.5 text-[9.5px] text-[var(--fg-secondary)]">
                          {entry.duration_ms}ms
                        </span>
                      )}
                      {entry.decision && (
                        <span className="rounded bg-[var(--accent-soft)] px-1 py-0.5 text-[9.5px] text-[var(--accent)]">
                          {entry.decision}
                        </span>
                      )}
                      {entry.outcome && (
                        <span className="rounded bg-[var(--status-success-bg)] px-1 py-0.5 text-[9.5px] text-[var(--status-success)]">
                          {entry.outcome}
                        </span>
                      )}
                    </div>

                    {fields.length > 0 && (
                      <div className="mt-1 flex flex-wrap gap-1">
                        {fields.map(([k, v]) => (
                          <span
                            key={k}
                            className="rounded border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-1.5 py-0.5 text-[9.5px] text-[var(--fg-muted)]"
                          >
                            {k}=<span className="text-[var(--fg-secondary)]">{v}</span>
                          </span>
                        ))}
                      </div>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
}
