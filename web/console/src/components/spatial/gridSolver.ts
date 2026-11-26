export const GRID_COLS = 12;
export const GRID_ROWS = 7;

export interface GridRect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface WidgetLayoutItem extends GridRect {
  id: string;
  minW: number;
  minH: number;
  collapsed: boolean;
  prevRect?: GridRect | null;
}

export type ResizeEdge = "n" | "s" | "e" | "w" | "ne" | "nw" | "se" | "sw";

export function rectsOverlap(a: GridRect, b: GridRect): boolean {
  return a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y;
}

export function isWithinGrid(rect: GridRect): boolean {
  return (
    rect.x >= 0 &&
    rect.y >= 0 &&
    rect.w >= 1 &&
    rect.h >= 1 &&
    rect.x + rect.w <= GRID_COLS &&
    rect.y + rect.h <= GRID_ROWS
  );
}

export function canPlace(
  items: readonly WidgetLayoutItem[],
  candidate: GridRect,
  ignoreId?: string,
): boolean {
  if (!isWithinGrid(candidate)) return false;
  for (const item of items) {
    if (item.collapsed || item.id === ignoreId) continue;
    if (rectsOverlap(item, candidate)) return false;
  }
  return true;
}

export function findFreeSlot(
  items: readonly WidgetLayoutItem[],
  w: number,
  h: number,
  ignoreId?: string,
): GridRect | null {
  for (let y = 0; y <= GRID_ROWS - h; y += 1) {
    for (let x = 0; x <= GRID_COLS - w; x += 1) {
      const candidate = { x, y, w, h };
      if (canPlace(items, candidate, ignoreId)) {
        return candidate;
      }
    }
  }
  return null;
}

type PushDir = "left" | "right" | "up" | "down";

function pushNeighbors(
  items: WidgetLayoutItem[],
  blockerId: string,
  dir: PushDir,
  visited: Set<string>,
): boolean {
  const blocker = items.find((i) => i.id === blockerId);
  if (!blocker) return false;

  for (const other of items) {
    if (other.collapsed || other.id === blockerId) continue;
    if (!rectsOverlap(blocker, other)) continue;
    if (visited.has(other.id)) return false;

    const next = { ...other };
    if (dir === "right") {
      const overlap = blocker.x + blocker.w - other.x;
      if (other.w - overlap >= other.minW) {
        next.x += overlap;
        next.w -= overlap;
      } else {
        const shift = overlap;
        if (other.x + other.w + shift > GRID_COLS) return false;
        next.x += shift;
      }
    } else if (dir === "left") {
      const overlap = other.x + other.w - blocker.x;
      if (other.w - overlap >= other.minW) {
        next.w -= overlap;
      } else {
        const shift = overlap;
        if (other.x - shift < 0) return false;
        next.x -= shift;
      }
    } else if (dir === "down") {
      const overlap = blocker.y + blocker.h - other.y;
      if (other.h - overlap >= other.minH) {
        next.y += overlap;
        next.h -= overlap;
      } else {
        const shift = overlap;
        if (other.y + other.h + shift > GRID_ROWS) return false;
        next.y += shift;
      }
    } else if (dir === "up") {
      const overlap = other.y + other.h - blocker.y;
      if (other.h - overlap >= other.minH) {
        next.h -= overlap;
      } else {
        const shift = overlap;
        if (other.y - shift < 0) return false;
        next.y -= shift;
      }
    }

    if (!isWithinGrid(next)) return false;
    other.x = next.x;
    other.y = next.y;
    other.w = next.w;
    other.h = next.h;

    visited.add(other.id);
    if (!pushNeighbors(items, other.id, dir, visited)) {
      return false;
    }
  }

  return true;
}

export function solveResizeFromSnapshot(
  snapshot: readonly WidgetLayoutItem[],
  widgetId: string,
  edge: ResizeEdge,
  dxCells: number,
  dyCells: number,
): { items: WidgetLayoutItem[]; blocked: boolean } {
  const working = snapshot.map((item) => ({ ...item }));
  const target = working.find((i) => i.id === widgetId);
  if (!target) return { items: working, blocked: true };

  let nextX = target.x;
  let nextY = target.y;
  let nextW = target.w;
  let nextH = target.h;

  if (edge.includes("e")) {
    nextW = Math.max(target.minW, Math.min(GRID_COLS - target.x, target.w + dxCells));
  }
  if (edge.includes("w")) {
    const maxShift = target.w - target.minW;
    const clampedDx = Math.max(-target.x, Math.min(maxShift, dxCells));
    nextX = target.x + clampedDx;
    nextW = target.w - clampedDx;
  }
  if (edge.includes("s")) {
    nextH = Math.max(target.minH, Math.min(GRID_ROWS - target.y, target.h + dyCells));
  }
  if (edge.includes("n")) {
    const maxShift = target.h - target.minH;
    const clampedDy = Math.max(-target.y, Math.min(maxShift, dyCells));
    nextY = target.y + clampedDy;
    nextH = target.h - clampedDy;
  }

  target.x = nextX;
  target.y = nextY;
  target.w = nextW;
  target.h = nextH;

  const dirs: PushDir[] = [];
  if (edge.includes("e") && dxCells > 0) dirs.push("right");
  if (edge.includes("w") && dxCells < 0) dirs.push("left");
  if (edge.includes("s") && dyCells > 0) dirs.push("down");
  if (edge.includes("n") && dyCells < 0) dirs.push("up");

  for (const dir of dirs) {
    const visited = new Set<string>([widgetId]);
    if (!pushNeighbors(working, widgetId, dir, visited)) {
      return { items: snapshot.map((i) => ({ ...i })), blocked: true };
    }
  }

  // Final non-overlap verification
  for (let i = 0; i < working.length; i += 1) {
    const a = working[i];
    if (!a || a.collapsed) continue;
    for (let j = i + 1; j < working.length; j += 1) {
      const b = working[j];
      if (!b || b.collapsed) continue;
      if (rectsOverlap(a, b)) {
        return { items: snapshot.map((item) => ({ ...item })), blocked: true };
      }
    }
  }

  return { items: working, blocked: false };
}
