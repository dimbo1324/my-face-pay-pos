import { Pause, Play, Radio, X } from "lucide-react";
import { useMemo, useState } from "react";
import type { LogEntry } from "@/api/types";
import { PerimeterFrame } from "@/components/scroll/PerimeterFrame";
import { ScrollArea } from "@/components/scroll/ScrollArea";
import { useI18n } from "@/i18n/useI18n";

const TAIL_SIZE = 60;

export interface CliLogsTailProps {
  entries: readonly LogEntry[];
  onClose: () => void;
}

export function CliLogsTail({ entries, onClose }: CliLogsTailProps) {
  const { t } = useI18n();
  const [pausedAtId, setPausedAtId] = useState<number | null>(null);
  const [clearedBeforeId, setClearedBeforeId] = useState(0);

  const visible = useMemo(
    () =>
      entries
        .filter((e) => e.id > clearedBeforeId && (pausedAtId === null || e.id <= pausedAtId))
        .slice(-TAIL_SIZE),
    [entries, clearedBeforeId, pausedAtId],
  );
  const latestId = entries[entries.length - 1]?.id ?? 0;
  const paused = pausedAtId !== null;

  return (
    <PerimeterFrame
      as="section"
      aria-label={t.cli.tailTitle}
      className="flex h-[190px] shrink-0 flex-col overflow-hidden rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-pane)]"
    >
      <div className="flex items-center justify-between border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-1.5">
        <div className="flex items-center gap-1.5 font-mono text-[10.5px] font-semibold text-[var(--fg-primary)]">
          <Radio aria-hidden className="h-3 w-3 text-[var(--accent)]" />
          <span>{t.cli.tailTitle}</span>
          {paused && (
            <span className="font-normal text-[var(--status-warning)]">· {t.cli.tailPaused}</span>
          )}
        </div>
        <div className="flex items-center gap-1">
          <button
            type="button"
            onClick={() => setPausedAtId(paused ? null : latestId)}
            aria-pressed={paused}
            aria-label={paused ? t.cli.resumeTail : t.cli.pauseTail}
            title={paused ? t.cli.resumeTail : t.cli.pauseTail}
            className="rounded px-2 py-0.5 text-[var(--fg-secondary)] hover:bg-[var(--bg-hover)]"
          >
            {paused ? <Play className="h-3 w-3" /> : <Pause className="h-3 w-3" />}
          </button>
          <button
            type="button"
            onClick={() => setClearedBeforeId(latestId)}
            className="rounded px-2 py-0.5 font-mono text-[10px] text-[var(--fg-secondary)] hover:bg-[var(--bg-hover)]"
          >
            {t.cli.clearTail}
          </button>
          <button
            type="button"
            onClick={onClose}
            className="rounded p-0.5 text-[var(--fg-muted)] hover:text-[var(--fg-primary)]"
            aria-label={t.cli.closeTail}
            title={t.cli.closeTail}
          >
            <X aria-hidden className="h-3.5 w-3.5" />
          </button>
        </div>
      </div>
      <ScrollArea
        className="flex-1"
        viewportClassName="p-2 font-mono text-[11px]"
        aria-live={paused ? "off" : "polite"}
      >
        {visible.length === 0 ? (
          <div className="p-2 text-center text-[var(--fg-muted)]">{t.cli.tailEmpty}</div>
        ) : (
          visible.map((entry) => (
            <div key={entry.id} className="enter-rise flex items-center gap-2 py-0.5">
              <span className="shrink-0 text-[var(--fg-muted)]">
                {entry.timestamp.slice(11, 23)}
              </span>
              <span className="shrink-0 font-bold text-[var(--accent)]">{entry.level}</span>
              <span className="shrink-0 text-[var(--fg-secondary)]">{entry.service}</span>
              <span className="truncate text-[var(--fg-primary)]" title={entry.message}>
                {entry.message}
              </span>
            </div>
          ))
        )}
      </ScrollArea>
    </PerimeterFrame>
  );
}
