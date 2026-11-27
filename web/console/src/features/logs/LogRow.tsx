import { Star } from "lucide-react";
import { memo } from "react";
import type { LogEntry } from "@/api/types";
import { cn } from "@/shared/lib/cn";
import { segmentHighlight } from "@/store/logFilter";
import { formatLogTime, severityStyle } from "./logFormat";

const MAX_INLINE_FIELDS = 6;

export interface LogRowLabels {
  toggleBookmark: string;
  openTrace: string;
}

export interface LogRowProps {
  entry: LogEntry;
  rowIndex: number;
  start: number;
  search: string;
  starred: boolean;
  fresh: boolean;
  focused: boolean;
  labels: LogRowLabels;
  measureRef: (node: HTMLElement | null) => void;
  onInspect: (entry: LogEntry) => void;
  onToggleBookmark: (entryId: number) => void;
  onOpenTrace: (requestId: string) => void;
  onFocusRow: (rowIndex: number) => void;
}

function LogRowView({
  entry,
  rowIndex,
  start,
  search,
  starred,
  fresh,
  focused,
  labels,
  measureRef,
  onInspect,
  onToggleBookmark,
  onOpenTrace,
  onFocusRow,
}: LogRowProps) {
  const sev = severityStyle(entry.level);
  let offset = 0;
  const segments = segmentHighlight(entry.message, search).map((segment) => {
    const segmentStart = offset;
    offset += segment.text.length;
    return { ...segment, start: segmentStart };
  });
  const fields = Object.entries(entry.fields).slice(0, MAX_INLINE_FIELDS);
  const requestId = entry.request_id;

  return (
    // biome-ignore lint/a11y/useSemanticElements: virtualised grid row; keyboard is handled by the parent grid
    // biome-ignore lint/a11y/useKeyWithClickEvents: Enter and Space on the focused row are handled by the parent grid
    <div
      ref={measureRef}
      role="row"
      aria-rowindex={rowIndex + 1}
      aria-selected={focused}
      data-index={rowIndex}
      data-row-index={rowIndex}
      tabIndex={focused ? 0 : -1}
      onFocus={() => onFocusRow(rowIndex)}
      onClick={() => onInspect(entry)}
      style={{
        position: "absolute",
        top: 0,
        left: 0,
        width: "100%",
        transform: `translateY(${start}px)`,
        borderLeft: `3px solid ${sev.bar}`,
      }}
      className={cn(
        fresh && "enter-rise",
        "group flex cursor-pointer items-start gap-2 border-b border-[var(--border-subtle)] px-2.5 py-1.5 outline-none transition-colors hover:bg-[var(--bg-hover)] focus-visible:bg-[var(--bg-hover)] focus-visible:shadow-[inset_0_0_0_2px_var(--accent)]",
      )}
    >
      {/* biome-ignore lint/a11y/useSemanticElements: cell of a virtualised div grid */}
      {/* biome-ignore lint/a11y/useFocusableInteractive: the owning row carries the roving tabindex */}
      <div role="gridcell" className="flex min-w-0 flex-1 items-start gap-2">
        <button
          type="button"
          tabIndex={-1}
          aria-pressed={starred}
          aria-label={labels.toggleBookmark}
          onClick={(event) => {
            event.stopPropagation();
            onToggleBookmark(entry.id);
          }}
          className={cn(
            "mt-0.5 shrink-0 transition-colors",
            starred
              ? "text-[var(--status-warning)]"
              : "text-[var(--fg-muted)] opacity-35 group-hover:opacity-100 group-focus-visible:opacity-100",
          )}
        >
          <Star className={cn("h-3 w-3", starred && "fill-current")} aria-hidden="true" />
        </button>

        <time
          dateTime={entry.timestamp}
          title={entry.timestamp}
          className="shrink-0 text-[11px] text-[var(--fg-muted)] tabular-nums"
        >
          {formatLogTime(entry.timestamp)}
        </time>

        <span
          className="w-11 shrink-0 rounded px-1.5 py-0.5 text-center text-[9.5px] font-bold"
          style={{ background: sev.bg, color: sev.fg }}
        >
          {entry.level.slice(0, 5)}
        </span>

        <span className="shrink-0 rounded bg-[var(--bg-surface)] px-1.5 py-0.5 text-[10.5px] font-semibold text-[var(--fg-secondary)]">
          {entry.service}
        </span>

        {requestId && (
          <button
            type="button"
            tabIndex={-1}
            title={`${labels.openTrace}: ${requestId}`}
            onClick={(event) => {
              event.stopPropagation();
              onOpenTrace(requestId);
            }}
            className="shrink-0 rounded border border-[var(--accent-border)] bg-[var(--accent-soft)] px-1.5 py-0.5 text-[10px] font-semibold text-[var(--accent)] hover:underline"
          >
            {requestId.slice(0, 12)}
          </button>
        )}

        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-1.5 text-[12px] text-[var(--fg-primary)]">
            <span className="break-words">
              {segments.map((segment) =>
                segment.match ? (
                  <mark
                    key={`${entry.id}-s-${segment.start}`}
                    className="rounded bg-[var(--status-warning-bg)] px-0.5 text-[var(--status-warning)]"
                  >
                    {segment.text}
                  </mark>
                ) : (
                  <span key={`${entry.id}-s-${segment.start}`}>{segment.text}</span>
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
              {fields.map(([key, value]) => (
                <span
                  key={key}
                  className="rounded border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-1.5 py-0.5 text-[9.5px] text-[var(--fg-muted)]"
                >
                  {key}=<span className="text-[var(--fg-secondary)]">{value}</span>
                </span>
              ))}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}

export const LogRow = memo(LogRowView);
