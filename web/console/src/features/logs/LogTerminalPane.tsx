import { useVirtualizer } from "@tanstack/react-virtual";
import {
  AlertTriangle,
  ArrowDownToLine,
  Pause,
  Play,
  RotateCcw,
  Search,
  Star,
  X,
} from "lucide-react";
import { useCallback, useEffect, useId, useMemo, useRef, useState } from "react";
import { consoleApi } from "@/api/client";
import type { LogEntry } from "@/api/types";
import { ScrollArea } from "@/components/scroll/ScrollArea";
import { useI18n } from "@/i18n/useI18n";
import { cn } from "@/shared/lib/cn";
import {
  FOCUS_RING,
  TOOLBAR_BUTTON,
  TOOLBAR_BUTTON_ACTIVE,
  TOOLBAR_BUTTON_IDLE,
  TOOLBAR_CONTROL,
} from "@/shared/lib/controls";
import {
  filterEntriesForTab,
  hasActiveFilters,
  type LogTabState,
  searchQueryError,
} from "@/store/logFilter";
import { useConsoleStore } from "@/store/useConsoleStore";
import { ExportMenu } from "./ExportMenu";
import { LogRow, type LogRowLabels } from "./LogRow";
import {
  buildServiceOptions,
  clampIndex,
  type ExportFormat,
  LOG_CATEGORIES,
  nextRowIndex,
  SEVERITY_OPTIONS,
} from "./logFormat";

const FRESH_ROW_MS = 400;

const ESTIMATED_ROW_HEIGHT = 38;
const PAGE_ROWS = 12;
const NAVIGATION_KEYS = new Set(["ArrowDown", "ArrowUp", "PageDown", "PageUp", "Home", "End"]);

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

  const searchId = useId();
  const searchErrorId = useId();
  const scrollRef = useRef<HTMLDivElement | null>(null);
  const [focusedIndex, setFocusedIndex] = useState(-1);

  const serviceOptions = useMemo(
    () => buildServiceOptions((status?.services ?? []).map((s) => s.service)),
    [status?.services],
  );

  const searchError = useMemo(() => searchQueryError(tab.search), [tab.search]);
  const sourceCount = tab.paused ? tab.pausedSnapshot.length : entries.length;
  const filtered = useMemo(
    () => filterEntriesForTab(entries, tab, bookmarks),
    [bookmarks, entries, tab],
  );

  const virtualizer = useVirtualizer({
    count: filtered.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => ESTIMATED_ROW_HEIGHT,
    overscan: 18,
    initialRect: { width: 960, height: 640 },
  });

  useEffect(() => {
    if (tab.autoScroll && !tab.paused && filtered.length > 0) {
      virtualizer.scrollToIndex(filtered.length - 1, { align: "end" });
    }
  }, [filtered.length, tab.autoScroll, tab.paused, virtualizer]);

  const newestId = filtered.length > 0 ? (filtered[filtered.length - 1]?.id ?? 0) : 0;
  const freshBaseline = useRef(newestId);

  useEffect(() => {
    const timer = window.setTimeout(() => {
      freshBaseline.current = Math.max(freshBaseline.current, newestId);
    }, FRESH_ROW_MS);
    return () => window.clearTimeout(timer);
  }, [newestId]);

  useEffect(() => {
    setFocusedIndex((current) => (current >= filtered.length ? filtered.length - 1 : current));
  }, [filtered.length]);

  const handleTraceClick = useCallback(
    (requestId: string) => {
      if (onSelectTrace) {
        onSelectTrace(requestId);
      } else {
        openTraceInTraces(requestId);
      }
    },
    [onSelectTrace, openTraceInTraces],
  );

  const triggerExport = (format: ExportFormat) => {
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

  const focusRow = (index: number) => {
    if (index < 0) return;
    setFocusedIndex(index);
    virtualizer.scrollToIndex(index, { align: "auto" });
    window.requestAnimationFrame(() => {
      scrollRef.current
        ?.querySelector<HTMLElement>(`[data-row-index="${index}"]`)
        ?.focus({ preventScroll: true });
    });
  };

  const onGridKeyDown = (event: React.KeyboardEvent<HTMLDivElement>) => {
    if (NAVIGATION_KEYS.has(event.key)) {
      event.preventDefault();
      focusRow(nextRowIndex(event.key, focusedIndex, filtered.length, PAGE_ROWS));
      return;
    }
    if (event.key === "Enter" || event.key === " ") {
      const target = event.target as HTMLElement;
      const index = Number(target.dataset.rowIndex);
      const entry = Number.isInteger(index) ? filtered[index] : undefined;
      if (entry) {
        event.preventDefault();
        setInspectedEntry(entry);
      }
    }
  };

  const rowLabels: LogRowLabels = useMemo(
    () => ({ toggleBookmark: t.logs.toggleBookmark, openTrace: t.logs.openTrace }),
    [t.logs.openTrace, t.logs.toggleBookmark],
  );

  const onInspect = useCallback((entry: LogEntry) => setInspectedEntry(entry), [setInspectedEntry]);

  const filtersActive = hasActiveFilters(tab);
  const rovingIndex = clampIndex(Math.max(0, focusedIndex), filtered.length);

  let emptyMessage: string | null = null;
  if (searchError) {
    emptyMessage = t.logs.invalidRegex;
  } else if (sourceCount === 0) {
    emptyMessage = t.logs.noLogsYet;
  } else if (filtered.length === 0) {
    emptyMessage = t.logs.noEntries;
  }

  return (
    <div className="flex h-full min-h-0 flex-col bg-[var(--bg-pane)]">
      <div className="flex flex-wrap items-center gap-1.5 border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-2">
        <select
          aria-label={t.logs.categoryFilter}
          title={t.logs.categoryFilter}
          value={tab.category}
          onChange={(e) => updateTabFilter(tab.id, { category: e.target.value })}
          className={cn(TOOLBAR_CONTROL, FOCUS_RING)}
        >
          {LOG_CATEGORIES.map((cat) => (
            <option key={cat} value={cat}>
              {cat === "all" ? t.logs.allCategories : cat}
            </option>
          ))}
        </select>

        <select
          aria-label={t.logs.serviceFilter}
          title={t.logs.serviceFilter}
          value={tab.service}
          onChange={(e) => updateTabFilter(tab.id, { service: e.target.value })}
          className={cn(TOOLBAR_CONTROL, FOCUS_RING, "max-w-[160px]")}
        >
          <option value="all">{t.logs.allServices}</option>
          {serviceOptions.map((svc) => (
            <option key={svc} value={svc}>
              {svc}
            </option>
          ))}
        </select>

        <select
          aria-label={t.logs.levelFilter}
          title={t.logs.levelFilter}
          value={tab.level}
          onChange={(e) => updateTabFilter(tab.id, { level: e.target.value })}
          className={cn(TOOLBAR_CONTROL, FOCUS_RING)}
        >
          <option value="all">{t.logs.allLevels}</option>
          {SEVERITY_OPTIONS.map((opt) => (
            <option key={opt.value} value={opt.value}>
              {opt.label}
            </option>
          ))}
        </select>

        <div className="relative flex min-w-[180px] flex-1 items-center">
          <label htmlFor={searchId} className="sr-only">
            {t.logs.searchLabel}
          </label>
          <Search
            className="pointer-events-none absolute left-2 h-3.5 w-3.5 text-[var(--fg-muted)]"
            aria-hidden="true"
          />
          <input
            id={searchId}
            type="search"
            value={tab.search}
            onChange={(e) => updateTabFilter(tab.id, { search: e.target.value })}
            placeholder={t.logs.filterPlaceholder}
            aria-invalid={searchError !== null}
            aria-describedby={searchError ? searchErrorId : undefined}
            spellCheck={false}
            className={cn(
              TOOLBAR_CONTROL,
              FOCUS_RING,
              "w-full pr-6 pl-7 placeholder:text-[var(--fg-muted)] [&::-webkit-search-cancel-button]:hidden",
              searchError &&
                "border-[var(--status-danger-border)] bg-[var(--status-danger-bg)] focus:border-[var(--status-danger)]",
            )}
          />
          {tab.search && (
            <button
              type="button"
              onClick={() => updateTabFilter(tab.id, { search: "" })}
              className={cn(
                "absolute right-1.5 rounded text-[var(--fg-muted)] hover:text-[var(--fg-primary)]",
                FOCUS_RING,
              )}
              aria-label={t.logs.clearSearch}
            >
              <X className="h-3 w-3" aria-hidden="true" />
            </button>
          )}
        </div>

        <button
          type="button"
          aria-pressed={tab.bookmarksOnly}
          aria-label={t.logs.bookmarksOnly}
          title={t.logs.bookmarksOnly}
          onClick={() => updateTabFilter(tab.id, { bookmarksOnly: !tab.bookmarksOnly })}
          className={cn(
            TOOLBAR_BUTTON,
            FOCUS_RING,
            "px-2",
            tab.bookmarksOnly
              ? "border-[var(--status-warning-border)] bg-[var(--status-warning-bg)] text-[var(--status-warning)]"
              : TOOLBAR_BUTTON_IDLE,
          )}
        >
          <Star
            className={cn("h-3.5 w-3.5", tab.bookmarksOnly && "fill-current")}
            aria-hidden="true"
          />
        </button>

        <button
          type="button"
          aria-pressed={tab.paused}
          aria-label={tab.paused ? t.logs.resume : t.logs.pause}
          title={tab.paused ? t.logs.resume : t.logs.pause}
          onClick={() => toggleTabPause(tab.id)}
          className={cn(
            TOOLBAR_BUTTON,
            FOCUS_RING,
            "px-2 font-mono",
            tab.paused
              ? "border-[var(--status-warning-border)] bg-[var(--status-warning-bg)] text-[var(--status-warning)]"
              : TOOLBAR_BUTTON_IDLE,
          )}
        >
          {tab.paused ? (
            <Play className="h-3.5 w-3.5" aria-hidden="true" />
          ) : (
            <Pause className="h-3.5 w-3.5" aria-hidden="true" />
          )}
          {tab.paused && tab.bufferedCount > 0 && <span>+{tab.bufferedCount}</span>}
        </button>

        <button
          type="button"
          aria-pressed={tab.autoScroll}
          aria-label={t.logs.autoScroll}
          title={t.logs.autoScroll}
          onClick={() => updateTabFilter(tab.id, { autoScroll: !tab.autoScroll })}
          className={cn(
            TOOLBAR_BUTTON,
            FOCUS_RING,
            "px-2",
            tab.autoScroll ? TOOLBAR_BUTTON_ACTIVE : TOOLBAR_BUTTON_IDLE,
          )}
        >
          <ArrowDownToLine className="h-3.5 w-3.5" aria-hidden="true" />
        </button>

        <ExportMenu disabled={searchError !== null} onExport={triggerExport} />

        <button
          type="button"
          disabled={!filtersActive}
          onClick={resetFilters}
          aria-label={t.logs.clearFilters}
          title={t.logs.clearFilters}
          className={cn(TOOLBAR_BUTTON, TOOLBAR_BUTTON_IDLE, FOCUS_RING, "px-2")}
        >
          <RotateCcw className="h-3.5 w-3.5" aria-hidden="true" />
        </button>

        <output
          aria-label={t.logs.countLabel}
          title={t.logs.countLabel}
          className="ml-auto font-mono text-[10.5px] text-[var(--fg-muted)] tabular-nums"
        >
          {filtered.length} / {sourceCount}
        </output>
      </div>

      {searchError && (
        <p
          id={searchErrorId}
          role="alert"
          className="flex items-center gap-1.5 border-b border-[var(--status-danger-border)] bg-[var(--status-danger-bg)] px-2.5 py-1 font-mono text-[10.5px] text-[var(--status-danger)]"
        >
          <AlertTriangle className="h-3 w-3 shrink-0" aria-hidden="true" />
          <span className="truncate">
            {t.logs.invalidRegex}: {searchError}
          </span>
        </p>
      )}

      {(tab.requestId || tab.file || tab.paused) && (
        <div className="flex flex-wrap items-center gap-1.5 border-b border-[var(--border-subtle)] bg-[var(--bg-card)] px-2.5 py-1">
          {tab.paused && (
            <span className="font-mono text-[10.5px] text-[var(--status-warning)]">
              {t.logs.pausedNotice}
              {tab.bufferedCount > 0 ? ` (+${tab.bufferedCount})` : ""}
            </span>
          )}
          {tab.requestId && (
            <span className="inline-flex items-center gap-1 rounded-full border border-[var(--accent-border)] bg-[var(--accent-soft)] px-2 py-0.5 font-mono text-[10.5px] text-[var(--accent)]">
              req:{tab.requestId}
              <button
                type="button"
                className={cn("rounded-full", FOCUS_RING)}
                onClick={() => updateTabFilter(tab.id, { requestId: "" })}
                aria-label={t.logs.removeRequestFilter}
              >
                <X className="h-3 w-3" aria-hidden="true" />
              </button>
            </span>
          )}
          {tab.file && (
            <span className="inline-flex items-center gap-1 rounded-full border border-[var(--status-info-border)] bg-[var(--status-info-bg)] px-2 py-0.5 font-mono text-[10.5px] text-[var(--status-info)]">
              file:{tab.file}
              <button
                type="button"
                className={cn("rounded-full", FOCUS_RING)}
                onClick={() => updateTabFilter(tab.id, { file: "" })}
                aria-label={t.logs.removeFileFilter}
              >
                <X className="h-3 w-3" aria-hidden="true" />
              </button>
            </span>
          )}
        </div>
      )}

      <ScrollArea
        viewportRef={scrollRef}
        className="flex-1"
        viewportClassName="font-mono"
        style={{ fontSize: "var(--term-size)", fontFamily: "var(--font-term)" }}
      >
        {emptyMessage ? (
          <div className="flex h-full flex-col items-center justify-center gap-3 p-6 text-center text-[12.5px] text-[var(--fg-muted)]">
            <p>{emptyMessage}</p>
            {!searchError && sourceCount > 0 && filtersActive && (
              <button
                type="button"
                onClick={resetFilters}
                className={cn(TOOLBAR_BUTTON, TOOLBAR_BUTTON_IDLE, FOCUS_RING)}
              >
                <RotateCcw className="h-3 w-3" aria-hidden="true" />
                <span>{t.logs.clearFilters}</span>
              </button>
            )}
          </div>
        ) : (
          // biome-ignore lint/a11y/useSemanticElements: virtualised rows are absolutely positioned divs, a <table> cannot host them
          <div
            role="grid"
            aria-label={t.logs.logListLabel}
            aria-rowcount={filtered.length}
            aria-readonly="true"
            onKeyDown={onGridKeyDown}
            style={{
              height: `${virtualizer.getTotalSize()}px`,
              width: "100%",
              position: "relative",
            }}
          >
            {virtualizer.getVirtualItems().map((vRow) => {
              const entry = filtered[vRow.index];
              if (!entry) return null;
              return (
                <LogRow
                  key={entry.id}
                  entry={entry}
                  rowIndex={vRow.index}
                  start={vRow.start}
                  search={tab.search}
                  starred={bookmarks.has(entry.id)}
                  fresh={entry.id > freshBaseline.current}
                  focused={vRow.index === rovingIndex}
                  labels={rowLabels}
                  measureRef={virtualizer.measureElement}
                  onInspect={onInspect}
                  onToggleBookmark={toggleBookmark}
                  onOpenTrace={handleTraceClick}
                  onFocusRow={setFocusedIndex}
                />
              );
            })}
          </div>
        )}
      </ScrollArea>
    </div>
  );
}
