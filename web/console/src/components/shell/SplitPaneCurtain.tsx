import { GripHorizontal, GripVertical, PanelLeftOpen, PanelRightOpen } from "lucide-react";
import { type ReactNode, useCallback, useEffect, useRef, useState } from "react";
import { buildSafeStorage } from "@/api/client";
import { useI18n } from "@/i18n/useI18n";
import { cn } from "@/shared/lib/cn";

export interface SplitPaneCurtainProps {
  orientation?: "horizontal" | "vertical";
  initialRatio?: number;
  minRatio?: number;
  maxRatio?: number;
  storageKey?: string;
  firstLabel?: string;
  secondLabel?: string;
  first: ReactNode;
  second: ReactNode;
  className?: string;
}

const SNAP_CENTER = 50;
const SNAP_THRESHOLD = 1.8;
const COLLAPSE_THRESHOLD = 8;
const storage = buildSafeStorage();

function loadStoredRatio(storageKey: string | undefined, fallback: number): number {
  if (!storageKey) return fallback;
  const raw = storage.getItem(storageKey);
  if (!raw) return fallback;
  const parsed = Number.parseFloat(raw);
  return Number.isFinite(parsed) && parsed >= 0 && parsed <= 100 ? parsed : fallback;
}

export function SplitPaneCurtain({
  orientation = "horizontal",
  initialRatio = 50,
  minRatio = 12,
  maxRatio = 88,
  storageKey,
  firstLabel = "Pane A",
  secondLabel = "Pane B",
  first,
  second,
  className,
}: SplitPaneCurtainProps) {
  const { t } = useI18n();
  const stageRef = useRef<HTMLDivElement | null>(null);
  const rafRef = useRef<number | null>(null);
  const pendingRatioRef = useRef<number | null>(null);
  const lastExpandedRatioRef = useRef<number>(initialRatio);

  const [ratio, setRatio] = useState<number>(() => loadStoredRatio(storageKey, initialRatio));
  const [collapsed, setCollapsed] = useState<"first" | "second" | null>(null);
  const [dragging, setDragging] = useState(false);
  const [snapped, setSnapped] = useState(false);

  const isHorizontal = orientation === "horizontal";

  useEffect(() => {
    if (storageKey && collapsed === null) {
      storage.setItem(storageKey, ratio.toFixed(2));
    }
  }, [collapsed, ratio, storageKey]);

  const applyRatio = useCallback(
    (rawPct: number) => {
      if (rawPct < COLLAPSE_THRESHOLD) {
        setCollapsed("first");
        setSnapped(false);
        return;
      }
      if (rawPct > 100 - COLLAPSE_THRESHOLD) {
        setCollapsed("second");
        setSnapped(false);
        return;
      }

      setCollapsed(null);
      let next = Math.min(maxRatio, Math.max(minRatio, rawPct));
      const nearCenter = Math.abs(next - SNAP_CENTER) <= SNAP_THRESHOLD;
      if (nearCenter) {
        next = SNAP_CENTER;
      }
      setSnapped(nearCenter);
      lastExpandedRatioRef.current = next;
      setRatio(next);
    },
    [maxRatio, minRatio],
  );

  const handlePointerDown = (event: React.PointerEvent<HTMLDivElement>) => {
    if (event.button !== 0) return;
    event.preventDefault();
    event.currentTarget.setPointerCapture(event.pointerId);
    setDragging(true);
  };

  const handlePointerMove = (event: React.PointerEvent<HTMLDivElement>) => {
    if (!dragging || !stageRef.current) return;
    const rect = stageRef.current.getBoundingClientRect();
    const rawPct = isHorizontal
      ? ((event.clientX - rect.left) / Math.max(1, rect.width)) * 100
      : ((event.clientY - rect.top) / Math.max(1, rect.height)) * 100;

    pendingRatioRef.current = rawPct;
    if (rafRef.current === null) {
      rafRef.current = window.requestAnimationFrame(() => {
        rafRef.current = null;
        if (pendingRatioRef.current !== null) {
          applyRatio(pendingRatioRef.current);
          pendingRatioRef.current = null;
        }
      });
    }
  };

  const handlePointerUp = () => {
    if (!dragging) return;
    setDragging(false);
  };

  const handleKeyDown = (event: React.KeyboardEvent<HTMLDivElement>) => {
    const step = event.shiftKey ? 10 : 2;
    const decKey = isHorizontal ? "ArrowLeft" : "ArrowUp";
    const incKey = isHorizontal ? "ArrowRight" : "ArrowDown";

    if (event.key === decKey) {
      event.preventDefault();
      applyRatio((collapsed === "second" ? 90 : ratio) - step);
    } else if (event.key === incKey) {
      event.preventDefault();
      applyRatio((collapsed === "first" ? 10 : ratio) + step);
    } else if (event.key === "Enter") {
      event.preventDefault();
      setCollapsed(null);
      setSnapped(true);
      setRatio(SNAP_CENTER);
    }
  };

  const restorePane = () => {
    setCollapsed(null);
    setRatio(lastExpandedRatioRef.current || SNAP_CENTER);
  };

  const firstPct = collapsed === "first" ? 0 : collapsed === "second" ? 100 : Math.round(ratio);
  const secondPct = 100 - firstPct;

  return (
    <div
      ref={stageRef}
      data-orientation={orientation}
      className={cn(
        "relative flex h-full min-h-0 w-full min-w-0 overflow-hidden rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-1.5",
        isHorizontal ? "flex-row" : "flex-col",
        dragging && "select-none",
        className,
      )}
    >
      {/* First Pane or Collapsed Rail */}
      {collapsed === "first" ? (
        <button
          type="button"
          onClick={restorePane}
          className={cn(
            "flex shrink-0 items-center justify-center gap-2 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--fg-secondary)] transition-colors hover:border-[var(--accent-border)] hover:text-[var(--fg-primary)]",
            isHorizontal ? "w-[42px] flex-col py-3" : "h-[42px] flex-row px-3",
          )}
          title={t.splitPane.restorePane}
        >
          <PanelLeftOpen className="h-4 w-4 text-[var(--accent)]" />
          <span
            className="font-mono text-[10.5px] font-semibold tracking-wide"
            style={isHorizontal ? { writingMode: "vertical-rl" } : undefined}
          >
            {firstLabel}
          </span>
        </button>
      ) : (
        <div
          className="pane-container flex min-h-0 min-w-0 flex-col overflow-hidden rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-pane)]"
          style={{
            flexBasis: collapsed === "second" ? "calc(100% - 48px)" : `calc(${ratio}% - 9px)`,
            flexGrow: collapsed === "second" ? 1 : 0,
            flexShrink: 0,
            transition: dragging ? "none" : "flex-basis 260ms var(--ease-out-expo)",
          }}
        >
          {first}
        </div>
      )}

      {/* Draggable 18px Seam */}
      {collapsed === null && (
        // biome-ignore lint/a11y/useSemanticElements: interactive drag handle requires child grip visuals
        <div
          role="separator"
          tabIndex={0}
          aria-label={t.splitPane.separatorLabel}
          aria-orientation={isHorizontal ? "vertical" : "horizontal"}
          aria-valuenow={Math.round(ratio)}
          aria-valuemin={minRatio}
          aria-valuemax={maxRatio}
          onPointerDown={handlePointerDown}
          onPointerMove={handlePointerMove}
          onPointerUp={handlePointerUp}
          onPointerCancel={handlePointerUp}
          onDoubleClick={() => {
            setCollapsed(null);
            setRatio(SNAP_CENTER);
            setSnapped(true);
          }}
          onKeyDown={handleKeyDown}
          title={t.splitPane.resetSplit}
          className={cn(
            "group relative z-20 flex shrink-0 items-center justify-center outline-none",
            isHorizontal ? "w-[18px] cursor-col-resize" : "h-[18px] cursor-row-resize",
          )}
        >
          <div
            className={cn(
              "rounded-full transition-all",
              isHorizontal ? "h-12 w-1 group-hover:h-16" : "h-1 w-12 group-hover:w-16",
              dragging || snapped
                ? "bg-[var(--accent)] shadow-[0_0_12px_var(--accent-glow)]"
                : "bg-[var(--border-default)] group-hover:bg-[var(--accent)]",
            )}
          />
          <span className="pointer-events-none absolute text-[var(--fg-muted)] opacity-0 transition-opacity group-hover:opacity-100">
            {isHorizontal ? (
              <GripVertical className="h-3.5 w-3.5" />
            ) : (
              <GripHorizontal className="h-3.5 w-3.5" />
            )}
          </span>
        </div>
      )}

      {/* Second Pane or Collapsed Rail */}
      {collapsed === "second" ? (
        <button
          type="button"
          onClick={restorePane}
          className={cn(
            "ml-1.5 flex shrink-0 items-center justify-center gap-2 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--fg-secondary)] transition-colors hover:border-[var(--accent-border)] hover:text-[var(--fg-primary)]",
            isHorizontal ? "w-[42px] flex-col py-3" : "mt-1.5 ml-0 h-[42px] flex-row px-3",
          )}
          title={t.splitPane.restorePane}
        >
          <PanelRightOpen className="h-4 w-4 text-[var(--accent)]" />
          <span
            className="font-mono text-[10.5px] font-semibold tracking-wide"
            style={isHorizontal ? { writingMode: "vertical-rl" } : undefined}
          >
            {secondLabel}
          </span>
        </button>
      ) : (
        <div
          className="pane-container flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-pane)]"
          style={{
            transition: dragging ? "none" : "flex-basis 260ms var(--ease-out-expo)",
          }}
        >
          {second}
        </div>
      )}

      {/* Floating Drag HUD */}
      {dragging && (
        <div className="glass-strong pointer-events-none absolute top-3 left-1/2 z-30 flex -translate-x-1/2 items-center gap-2 rounded-full px-3 py-1 font-mono text-[11px] font-semibold text-[var(--fg-primary)] shadow-lg">
          <span>
            {firstPct}% / {secondPct}%
          </span>
          {snapped && (
            <span className="rounded-full bg-[var(--accent)] px-1.5 py-0.5 text-[9.5px] font-bold text-[var(--accent-on)]">
              {t.splitPane.snapBadge}
            </span>
          )}
        </div>
      )}
    </div>
  );
}
