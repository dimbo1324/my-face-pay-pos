import {
  ChevronsLeft,
  ChevronsRight,
  ChevronsUp,
  GripHorizontal,
  GripVertical,
  PanelLeftOpen,
  PanelRightOpen,
} from "lucide-react";
import { type ReactNode, useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { buildSafeStorage } from "@/api/client";
import { PerimeterFrame } from "@/components/scroll/PerimeterFrame";
import { useI18n } from "@/i18n/useI18n";
import { cn } from "@/shared/lib/cn";
import {
  autoCollapse,
  type CurtainBounds,
  type CurtainPane,
  resolveDrag,
  restoreRatio,
  SNAP_CENTER,
} from "./curtainLayout";

export interface SplitPaneCurtainProps {
  orientation?: "horizontal" | "vertical";
  initialRatio?: number;
  minRatio?: number;
  maxRatio?: number;
  minFirstPx?: number;
  minSecondPx?: number;
  storageKey?: string;
  firstLabel?: string;
  secondLabel?: string;
  first: ReactNode;
  second: ReactNode;
  className?: string;
}

interface DragState {
  ratio: number;
  collapse: CurtainPane | null;
  snapped: boolean;
}

const HANDLE_PX = 18;
const PADDING_PX = 12;
const DEFAULT_MIN_PANE_PX = 260;
const storage = buildSafeStorage();

function loadStoredRatio(storageKey: string | undefined, fallback: number): number {
  if (!storageKey) return fallback;
  const raw = storage.getItem(storageKey);
  if (!raw) return fallback;
  const parsed = Number.parseFloat(raw);
  return Number.isFinite(parsed) && parsed >= 0 && parsed <= 100 ? parsed : fallback;
}

function useStageSize(
  ref: React.RefObject<HTMLDivElement | null>,
  horizontal: boolean,
): number {
  const [size, setSize] = useState(0);

  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const measure = () => {
      const rect = el.getBoundingClientRect();
      setSize(Math.max(0, (horizontal ? rect.width : rect.height) - HANDLE_PX - PADDING_PX));
    };
    measure();
    if (typeof ResizeObserver !== "function") return;
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    return () => observer.disconnect();
  }, [horizontal, ref]);

  return size;
}

export function SplitPaneCurtain({
  orientation = "horizontal",
  initialRatio = 50,
  minRatio = 12,
  maxRatio = 88,
  minFirstPx = DEFAULT_MIN_PANE_PX,
  minSecondPx = DEFAULT_MIN_PANE_PX,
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
  const isHorizontal = orientation === "horizontal";

  const [ratio, setRatio] = useState<number>(() => loadStoredRatio(storageKey, initialRatio));
  const [collapsed, setCollapsed] = useState<CurtainPane | null>(null);
  const [autoPick, setAutoPick] = useState<CurtainPane | null>(null);
  const [drag, setDrag] = useState<DragState | null>(null);
  const [snapped, setSnapped] = useState(false);
  const lastExpandedRatioRef = useRef<number>(ratio);

  const stagePx = useStageSize(stageRef, isHorizontal);
  const bounds: CurtainBounds = {
    stagePx: isHorizontal ? stagePx : 0,
    minFirstPx,
    minSecondPx,
    minRatio,
    maxRatio,
  };

  const forced = autoCollapse(ratio, bounds);
  const autoCollapsed = forced === null ? null : (autoPick ?? forced);
  const effectiveCollapsed = collapsed ?? autoCollapsed;
  const shownRatio = drag ? drag.ratio : restoreRatio(ratio, bounds);

  useEffect(() => {
    if (storageKey && collapsed === null) {
      storage.setItem(storageKey, ratio.toFixed(2));
    }
  }, [collapsed, ratio, storageKey]);

  useEffect(() => {
    if (forced === null) setAutoPick(null);
  }, [forced]);

  const commit = useCallback((next: DragState) => {
    if (next.collapse) {
      setCollapsed(next.collapse);
      setSnapped(false);
      return;
    }
    setCollapsed(null);
    setSnapped(next.snapped);
    lastExpandedRatioRef.current = next.ratio;
    setRatio(next.ratio);
  }, []);

  const pointerRatio = (event: React.PointerEvent<HTMLDivElement>): number | null => {
    const stage = stageRef.current;
    if (!stage) return null;
    const rect = stage.getBoundingClientRect();
    return isHorizontal
      ? ((event.clientX - rect.left) / Math.max(1, rect.width)) * 100
      : ((event.clientY - rect.top) / Math.max(1, rect.height)) * 100;
  };

  const handlePointerDown = (event: React.PointerEvent<HTMLDivElement>) => {
    if (event.button !== 0) return;
    event.preventDefault();
    event.currentTarget.setPointerCapture(event.pointerId);
    setDrag({ ratio: shownRatio, collapse: null, snapped });
  };

  const handlePointerMove = (event: React.PointerEvent<HTMLDivElement>) => {
    if (!drag) return;
    const raw = pointerRatio(event);
    if (raw === null) return;
    pendingRatioRef.current = raw;
    if (rafRef.current !== null) return;
    rafRef.current = window.requestAnimationFrame(() => {
      rafRef.current = null;
      const pending = pendingRatioRef.current;
      pendingRatioRef.current = null;
      if (pending !== null) setDrag(resolveDrag(pending, bounds));
    });
  };

  const handlePointerUp = () => {
    if (!drag) return;
    if (rafRef.current !== null) {
      window.cancelAnimationFrame(rafRef.current);
      rafRef.current = null;
    }
    const finalState =
      pendingRatioRef.current === null ? drag : resolveDrag(pendingRatioRef.current, bounds);
    pendingRatioRef.current = null;
    setDrag(null);
    commit(finalState);
  };

  const handleKeyDown = (event: React.KeyboardEvent<HTMLDivElement>) => {
    const step = event.shiftKey ? 10 : 2;
    const decKey = isHorizontal ? "ArrowLeft" : "ArrowUp";
    const incKey = isHorizontal ? "ArrowRight" : "ArrowDown";

    if (event.key === decKey) {
      event.preventDefault();
      commit(resolveDrag(shownRatio - step, bounds));
    } else if (event.key === incKey) {
      event.preventDefault();
      commit(resolveDrag(shownRatio + step, bounds));
    } else if (event.key === "Enter") {
      event.preventDefault();
      commit(resolveDrag(SNAP_CENTER, bounds));
    }
  };

  const restorePane = (pane: CurtainPane) => {
    setAutoPick(pane === "first" ? "second" : "first");
    setCollapsed(null);
    setRatio(restoreRatio(lastExpandedRatioRef.current || SNAP_CENTER, bounds));
  };

  const dragging = drag !== null;
  const pendingCollapse = drag?.collapse ?? null;
  const shownCollapse = pendingCollapse ?? effectiveCollapsed;
  const firstPct =
    shownCollapse === "first" ? 0 : shownCollapse === "second" ? 100 : Math.round(shownRatio);
  const secondPct = 100 - firstPct;

  const hint = (pane: CurtainPane) =>
    pendingCollapse === pane ? (
      <div className="curtain-collapse-hint" role="status">
        <span className="grid h-9 w-9 place-items-center rounded-full border border-[var(--accent-border)] bg-[var(--bg-card)] text-[var(--accent)]">
          {isHorizontal ? (
            pane === "first" ? (
              <ChevronsLeft className="h-4 w-4" aria-hidden="true" />
            ) : (
              <ChevronsRight className="h-4 w-4" aria-hidden="true" />
            )
          ) : (
            <ChevronsUp className="h-4 w-4" aria-hidden="true" />
          )}
        </span>
        <span className="text-[12px] font-semibold">{t.splitPane.releaseToCollapse}</span>
      </div>
    ) : null;

  const rail = (pane: CurtainPane) => {
    const Icon = pane === "first" ? PanelLeftOpen : PanelRightOpen;
    const label = pane === "first" ? firstLabel : secondLabel;
    const open = effectiveCollapsed === pane;
    return (
      <button
        type="button"
        onClick={() => restorePane(pane)}
        data-open={open ? "true" : "false"}
        data-side={pane}
        inert={!open}
        aria-hidden={!open}
        className={cn(
          "curtain-rail card-hover flex shrink-0 items-center justify-center gap-2 overflow-hidden rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--fg-secondary)] hover:text-[var(--fg-primary)]",
          isHorizontal ? "flex-col py-3" : "flex-row px-3",
        )}
        title={`${t.splitPane.restorePane}: ${label}`}
      >
        <Icon className="h-4 w-4 shrink-0 text-[var(--accent)]" />
        <span
          className="truncate font-mono text-[10.5px] font-semibold tracking-wide"
          style={isHorizontal ? { writingMode: "vertical-rl" } : undefined}
        >
          {label}
        </span>
      </button>
    );
  };

  const paneClass =
    "pane-container relative flex min-h-0 min-w-0 flex-col overflow-hidden rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-pane)]";
  const paneTransition = dragging
    ? "none"
    : "flex-basis var(--dur-slow) var(--ease-out-expo), flex-grow var(--dur-slow) var(--ease-out-expo), opacity var(--dur-base) var(--ease-standard)";
  const firstCollapsed = effectiveCollapsed === "first";
  const secondCollapsed = effectiveCollapsed === "second";
  const firstBasis = firstCollapsed
    ? "0px"
    : secondCollapsed
      ? "calc(100% - 48px)"
      : `calc(${shownRatio}% - ${HANDLE_PX / 2}px)`;

  return (
    <div
      ref={stageRef}
      data-orientation={orientation}
      data-dragging={dragging ? "true" : undefined}
      className={cn(
        "relative flex h-full min-h-0 w-full min-w-0 overflow-hidden rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-1.5",
        isHorizontal ? "flex-row" : "flex-col",
        dragging && "select-none",
        className,
      )}
    >
      {rail("first")}

      <PerimeterFrame
        className={cn(paneClass, pendingCollapse === "first" && "grayscale")}
        data-pane="first"
        data-collapsed={firstCollapsed ? "true" : undefined}
        inert={firstCollapsed}
        style={{
          flexBasis: firstBasis,
          flexGrow: secondCollapsed ? 1 : 0,
          flexShrink: 0,
          transition: paneTransition,
        }}
      >
        <div className="curtain-pane-body">{first}</div>
        {hint("first")}
      </PerimeterFrame>

      {/* biome-ignore lint/a11y/useSemanticElements: interactive drag handle requires child grip visuals */}
      <div
          role="separator"
          tabIndex={effectiveCollapsed === null ? 0 : -1}
          data-open={effectiveCollapsed === null ? "true" : "false"}
          inert={effectiveCollapsed !== null}
          aria-label={t.splitPane.separatorLabel}
          aria-orientation={isHorizontal ? "vertical" : "horizontal"}
          aria-valuenow={Math.round(shownRatio)}
          aria-valuemin={minRatio}
          aria-valuemax={maxRatio}
          onPointerDown={handlePointerDown}
          onPointerMove={handlePointerMove}
          onPointerUp={handlePointerUp}
          onPointerCancel={handlePointerUp}
          onDoubleClick={() => commit(resolveDrag(SNAP_CENTER, bounds))}
          onKeyDown={handleKeyDown}
          title={t.splitPane.resetSplit}
          className={cn(
            "curtain-handle group relative z-20 flex shrink-0 items-center justify-center rounded-md outline-none focus-visible:bg-[var(--accent-soft)]",
            isHorizontal ? "cursor-col-resize" : "cursor-row-resize",
          )}
        >
          <div
            className={cn(
              "rounded-full transition-all",
              isHorizontal ? "h-10 w-[3px] group-hover:h-14" : "h-[3px] w-10 group-hover:w-14",
              dragging || snapped
                ? "bg-[var(--accent)]"
                : "bg-[var(--border-strong)] group-hover:bg-[var(--accent)]",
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

      <PerimeterFrame
        className={cn(paneClass, pendingCollapse === "second" && "grayscale")}
        data-pane="second"
        data-collapsed={secondCollapsed ? "true" : undefined}
        inert={secondCollapsed}
        style={{
          flexBasis: "0px",
          flexGrow: secondCollapsed ? 0 : 1,
          flexShrink: 1,
          transition: paneTransition,
        }}
      >
        <div className="curtain-pane-body">{second}</div>
        {hint("second")}
      </PerimeterFrame>

      {rail("second")}

      {dragging && (
        <div
          className="curtain-badge flex items-center gap-2 rounded-full bg-[var(--accent)] px-3.5 py-1.5 font-mono text-[13px] font-bold text-[var(--accent-on)] shadow-[var(--shadow-md)] tabular-nums"
          data-testid="curtain-badge"
        >
          <span>
            {firstPct}% / {secondPct}%
          </span>
          {drag?.snapped && (
            <span className="rounded-full bg-[var(--accent-on)] px-1.5 py-0.5 text-[9.5px] font-bold text-[var(--accent)]">
              {t.splitPane.snapBadge}
            </span>
          )}
        </div>
      )}
    </div>
  );
}
