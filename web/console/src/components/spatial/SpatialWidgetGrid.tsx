import { GripHorizontal, Maximize2, Minimize2, Minus, RotateCcw } from "lucide-react";
import { type ReactNode, useCallback, useEffect, useRef, useState } from "react";
import { PerimeterFrame } from "@/components/scroll/PerimeterFrame";
import { ScrollArea } from "@/components/scroll/ScrollArea";
import { useI18n } from "@/i18n/useI18n";
import { cn } from "@/shared/lib/cn";
import {
  canPlace,
  findFreeSlot,
  GRID_COLS,
  GRID_ROWS,
  type GridRect,
  type ResizeEdge,
  solveResizeFromSnapshot,
  type WidgetLayoutItem,
} from "./gridSolver";

export interface SpatialWidgetSpec {
  id: string;
  title: string;
  badge?: string;
  defaultRect: GridRect;
  minW: number;
  minH: number;
  defaultCollapsed?: boolean;
  renderContent: () => ReactNode;
}

export interface SpatialWidgetGridProps {
  widgets: ReadonlyArray<SpatialWidgetSpec>;
  className?: string;
}

const GAP_PX = 10;

const RESIZE_HANDLES: ReadonlyArray<{
  edge: ResizeEdge;
  className: string;
}> = [
  { edge: "n", className: "top-0 inset-x-2.5 h-1.5 cursor-ns-resize" },
  { edge: "s", className: "bottom-0 inset-x-2.5 h-1.5 cursor-ns-resize" },
  { edge: "e", className: "right-0 inset-y-2.5 w-1.5 cursor-ew-resize" },
  { edge: "w", className: "left-0 inset-y-2.5 w-1.5 cursor-ew-resize" },
  { edge: "nw", className: "top-0 left-0 h-3 w-3 cursor-nwse-resize" },
  { edge: "ne", className: "top-0 right-0 h-3 w-3 cursor-nesw-resize" },
  { edge: "sw", className: "bottom-0 left-0 h-3 w-3 cursor-nesw-resize" },
  { edge: "se", className: "bottom-0 right-0 h-3 w-3 cursor-nwse-resize" },
];

function buildInitialLayout(widgets: ReadonlyArray<SpatialWidgetSpec>): WidgetLayoutItem[] {
  return widgets.map((w) => ({
    id: w.id,
    ...w.defaultRect,
    minW: w.minW,
    minH: w.minH,
    collapsed: Boolean(w.defaultCollapsed),
    prevRect: null,
  }));
}

export function SpatialWidgetGrid({ widgets, className }: SpatialWidgetGridProps) {
  const { t } = useI18n();
  const canvasRef = useRef<HTMLDivElement | null>(null);
  const [canvasSize, setCanvasSize] = useState({ width: 960, height: 560 });
  const [layout, setLayout] = useState<WidgetLayoutItem[]>(() => buildInitialLayout(widgets));
  const [dragState, setDragState] = useState<{
    id: string;
    startX: number;
    startY: number;
    originRect: GridRect;
    previewRect: GridRect;
    valid: boolean;
  } | null>(null);
  const [resizeState, setResizeState] = useState<{
    id: string;
    edge: ResizeEdge;
    startX: number;
    startY: number;
    snapshot: WidgetLayoutItem[];
    blocked: boolean;
  } | null>(null);

  useEffect(() => {
    const el = canvasRef.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const update = () => {
      setCanvasSize({
        width: Math.max(320, el.clientWidth),
        height: Math.max(280, el.clientHeight),
      });
    };
    update();
    const ro = new ResizeObserver(update);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const cellW = (canvasSize.width - GAP_PX * (GRID_COLS - 1)) / GRID_COLS;
  const cellH = (canvasSize.height - GAP_PX * (GRID_ROWS - 1)) / GRID_ROWS;

  const rectToStyle = useCallback(
    (rect: GridRect) => ({
      left: `${rect.x * (cellW + GAP_PX)}px`,
      top: `${rect.y * (cellH + GAP_PX)}px`,
      width: `${rect.w * cellW + (rect.w - 1) * GAP_PX}px`,
      height: `${rect.h * cellH + (rect.h - 1) * GAP_PX}px`,
    }),
    [cellH, cellW],
  );

  // Global pointer listeners during drag / resize
  useEffect(() => {
    if (!dragState && !resizeState) return;

    const onMove = (event: PointerEvent) => {
      if (dragState) {
        const dxCells = Math.round((event.clientX - dragState.startX) / (cellW + GAP_PX));
        const dyCells = Math.round((event.clientY - dragState.startY) / (cellH + GAP_PX));
        const nextX = Math.max(
          0,
          Math.min(GRID_COLS - dragState.originRect.w, dragState.originRect.x + dxCells),
        );
        const nextY = Math.max(
          0,
          Math.min(GRID_ROWS - dragState.originRect.h, dragState.originRect.y + dyCells),
        );
        const previewRect: GridRect = {
          x: nextX,
          y: nextY,
          w: dragState.originRect.w,
          h: dragState.originRect.h,
        };
        const valid = canPlace(layout, previewRect, dragState.id);
        setDragState((prev) => (prev ? { ...prev, previewRect, valid } : null));
      } else if (resizeState) {
        const dxCells = Math.round((event.clientX - resizeState.startX) / (cellW + GAP_PX));
        const dyCells = Math.round((event.clientY - resizeState.startY) / (cellH + GAP_PX));
        const solved = solveResizeFromSnapshot(
          resizeState.snapshot,
          resizeState.id,
          resizeState.edge,
          dxCells,
          dyCells,
        );
        setLayout(solved.items);
        setResizeState((prev) => (prev ? { ...prev, blocked: solved.blocked } : null));
      }
    };

    const onUp = () => {
      if (dragState?.valid) {
        setLayout((prev) =>
          prev.map((item) =>
            item.id === dragState.id ? { ...item, ...dragState.previewRect } : item,
          ),
        );
      }
      setDragState(null);
      setResizeState(null);
    };

    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    return () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
    };
  }, [cellH, cellW, dragState, layout, resizeState]);

  const collapseWidget = (id: string) => {
    setLayout((prev) => prev.map((item) => (item.id === id ? { ...item, collapsed: true } : item)));
  };

  const expandWidgetFromDock = (id: string) => {
    setLayout((prev) => {
      const target = prev.find((i) => i.id === id);
      if (!target) return prev;
      const direct = canPlace(prev, target, id)
        ? target
        : findFreeSlot(prev, target.w, target.h, id);
      const fallback = direct ?? findFreeSlot(prev, target.minW, target.minH, id);
      if (!fallback) return prev;
      return prev.map((item) =>
        item.id === id ? { ...item, ...fallback, collapsed: false } : item,
      );
    });
  };

  const toggleExpand2x = (id: string) => {
    setLayout((prev) => {
      const target = prev.find((i) => i.id === id);
      if (!target) return prev;
      if (target.prevRect) {
        const restored = target.prevRect;
        return prev.map((item) =>
          item.id === id ? { ...item, ...restored, prevRect: null } : item,
        );
      }
      const targetW = Math.min(GRID_COLS, target.w * 2);
      const targetH = Math.min(GRID_ROWS, Math.max(target.h + 1, Math.round(target.h * 1.5)));
      const solved = solveResizeFromSnapshot(
        prev,
        id,
        "se",
        targetW - target.w,
        targetH - target.h,
      );
      if (solved.blocked) return prev;
      return solved.items.map((item) =>
        item.id === id
          ? { ...item, prevRect: { x: target.x, y: target.y, w: target.w, h: target.h } }
          : item,
      );
    });
  };

  const expandAll = () => {
    setLayout(buildInitialLayout(widgets).map((i) => ({ ...i, collapsed: false })));
  };

  const collapseAll = () => {
    setLayout((prev) => prev.map((i) => ({ ...i, collapsed: true })));
  };

  const resetLayout = () => {
    setLayout(buildInitialLayout(widgets));
  };

  const specById = new Map(widgets.map((w) => [w.id, w]));
  const collapsedItems = layout.filter((i) => i.collapsed);
  const expandedItems = layout.filter((i) => !i.collapsed);

  return (
    <div className={cn("flex h-full min-h-0 w-full flex-col gap-2.5", className)}>
      {/* Sticky Top Dock + Toolbar */}
      <div className="glass-panel flex flex-wrap items-center justify-between gap-2 rounded-xl px-3 py-2">
        <div className="flex min-w-0 flex-wrap items-center gap-1.5">
          <span className="mr-1 font-mono text-[10px] uppercase tracking-wider text-[var(--fg-muted)]">
            {t.spatialGrid.dockLabel}:
          </span>
          {collapsedItems.length === 0 ? (
            <span className="text-[11px] text-[var(--fg-muted)]">{t.spatialGrid.dockEmpty}</span>
          ) : (
            collapsedItems.map((item) => {
              const spec = specById.get(item.id);
              if (!spec) return null;
              return (
                <button
                  key={item.id}
                  type="button"
                  onClick={() => expandWidgetFromDock(item.id)}
                  className="inline-flex items-center gap-1.5 rounded-full border border-[var(--border-default)] bg-[var(--bg-surface)] px-2.5 py-1 text-[11px] font-medium text-[var(--fg-primary)] transition-all hover:-translate-y-0.5 hover:border-[var(--accent-border)] hover:bg-[var(--accent-soft)]"
                >
                  <span className="h-1.5 w-1.5 rounded-full bg-[var(--accent)]" />
                  <span>{spec.title}</span>
                  {spec.badge && (
                    <span className="font-mono text-[10px] text-[var(--fg-muted)]">
                      {spec.badge}
                    </span>
                  )}
                </button>
              );
            })
          )}
        </div>

        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={expandAll}
            className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 py-1 text-[11px] text-[var(--fg-secondary)] hover:border-[var(--border-default)] hover:text-[var(--fg-primary)]"
          >
            {t.spatialGrid.expandAll}
          </button>
          <button
            type="button"
            onClick={collapseAll}
            className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 py-1 text-[11px] text-[var(--fg-secondary)] hover:border-[var(--border-default)] hover:text-[var(--fg-primary)]"
          >
            {t.spatialGrid.collapseAll}
          </button>
          <button
            type="button"
            onClick={resetLayout}
            className="inline-flex items-center gap-1 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 py-1 text-[11px] text-[var(--fg-secondary)] hover:border-[var(--accent-border)] hover:text-[var(--accent)]"
          >
            <RotateCcw className="h-3 w-3" />
            <span>{t.spatialGrid.resetLayout}</span>
          </button>
        </div>
      </div>

      {/* 12x7 Spatial Canvas */}
      <div
        ref={canvasRef}
        className="relative flex-1 overflow-hidden rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-pane)] p-0"
      >
        {/* Drop preview ghost */}
        {dragState && (
          <div
            className="pointer-events-none absolute z-10 flex items-center justify-center rounded-xl border-2 border-dashed transition-all duration-100"
            style={{
              ...rectToStyle(dragState.previewRect),
              borderColor: dragState.valid ? "var(--border-strong)" : "var(--status-danger)",
              background: dragState.valid ? "rgba(148, 163, 184, 0.14)" : "var(--status-danger-bg)",
            }}
          >
            {!dragState.valid && (
              <span className="rounded-full bg-[var(--status-danger)] px-2 py-0.5 font-mono text-[10px] font-bold text-white">
                {t.spatialGrid.blockedCollision}
              </span>
            )}
          </div>
        )}

        {expandedItems.map((item) => {
          const spec = specById.get(item.id);
          if (!spec) return null;
          const isDragging = dragState?.id === item.id;
          const isResizing = resizeState?.id === item.id;
          const isBlocked = isResizing && resizeState.blocked;

          return (
            <PerimeterFrame
              as="article"
              key={item.id}
              className={cn(
                "widget-container absolute flex flex-col overflow-hidden rounded-xl border bg-[var(--bg-card)] shadow-sm",
                isDragging ? "z-30 opacity-85 shadow-xl" : "z-20",
                isBlocked
                  ? "border-[var(--status-warning)] ring-1 ring-[var(--status-warning)]"
                  : "border-[var(--border-subtle)] hover:border-[var(--border-default)]",
              )}
              style={{
                ...rectToStyle(item),
                transition:
                  isDragging || isResizing
                    ? "none"
                    : "left 260ms var(--ease-out-expo), top 260ms var(--ease-out-expo), width 260ms var(--ease-out-expo), height 260ms var(--ease-out-expo)",
              }}
            >
              {/* Drag header */}
              <div
                onPointerDown={(event) => {
                  if (event.button !== 0) return;
                  if (event.target instanceof HTMLElement && event.target.closest("button")) {
                    return;
                  }
                  event.preventDefault();
                  setDragState({
                    id: item.id,
                    startX: event.clientX,
                    startY: event.clientY,
                    originRect: { x: item.x, y: item.y, w: item.w, h: item.h },
                    previewRect: { x: item.x, y: item.y, w: item.w, h: item.h },
                    valid: true,
                  });
                }}
                className="flex shrink-0 cursor-grab items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 active:cursor-grabbing"
              >
                <div className="flex min-w-0 items-center gap-1.5">
                  <GripHorizontal className="h-3.5 w-3.5 shrink-0 text-[var(--fg-muted)]" />
                  <span className="truncate text-[11.5px] font-semibold text-[var(--fg-primary)]">
                    {spec.title}
                  </span>
                  {spec.badge && (
                    <span className="rounded bg-[var(--accent-soft)] px-1.5 py-0.5 font-mono text-[9.5px] text-[var(--accent)]">
                      {spec.badge}
                    </span>
                  )}
                </div>

                <div className="flex items-center gap-0.5">
                  <button
                    type="button"
                    onClick={() => toggleExpand2x(item.id)}
                    className="grid h-5 w-5 place-items-center rounded text-[var(--fg-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--fg-primary)]"
                    title={item.prevRect ? t.spatialGrid.restoreSize : t.spatialGrid.expand2x}
                  >
                    {item.prevRect ? (
                      <Minimize2 className="h-3 w-3" />
                    ) : (
                      <Maximize2 className="h-3 w-3" />
                    )}
                  </button>
                  <button
                    type="button"
                    onClick={() => collapseWidget(item.id)}
                    className="grid h-5 w-5 place-items-center rounded text-[var(--fg-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--fg-primary)]"
                    title={t.spatialGrid.minimize}
                  >
                    <Minus className="h-3 w-3" />
                  </button>
                </div>
              </div>

              {/* Widget Body */}
              <ScrollArea className="flex-1" viewportClassName="p-2.5">
                {spec.renderContent()}
              </ScrollArea>

              {/* 8-Way Resize Handles */}
              {RESIZE_HANDLES.map(({ edge, className: handleClass }) => (
                <div
                  key={edge}
                  onPointerDown={(event) => {
                    if (event.button !== 0) return;
                    event.preventDefault();
                    event.stopPropagation();
                    setResizeState({
                      id: item.id,
                      edge,
                      startX: event.clientX,
                      startY: event.clientY,
                      snapshot: layout.map((i) => ({ ...i })),
                      blocked: false,
                    });
                  }}
                  className={cn("absolute z-30", handleClass)}
                />
              ))}
            </PerimeterFrame>
          );
        })}
      </div>
    </div>
  );
}
