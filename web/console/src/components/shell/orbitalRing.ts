export type RingDirection = -1 | 1;

export interface RingPosition {
  active: number;
  previous: number | null;
  direction: RingDirection;
  turn: number;
}

export function normalizeIndex(value: number, count: number): number {
  if (count <= 0) return 0;
  return ((Math.round(value) % count) + count) % count;
}

export function shortestSignedDelta(target: number, current: number, count: number): number {
  if (count <= 0) return 0;
  let diff = (((target - current) % count) + count) % count;
  if (diff > count / 2) {
    diff -= count;
  }
  return diff;
}

export function initialRingPosition(active: number): RingPosition {
  return { active, previous: null, direction: 1, turn: active };
}

/**
 * Moves the ring to `target`. `explicitStep` is the signed step the operator asked for
 * (arrow keys, wings): it fixes the direction even across the wrap from the last workspace
 * to the first. Without it the shortest arc decides. `turn` is unbounded and only grows or
 * shrinks by the travelled distance, so the compass needle never spins backwards on a wrap.
 */
export function advanceRing(
  position: RingPosition,
  target: number,
  count: number,
  explicitStep?: number,
): RingPosition {
  const next = normalizeIndex(target, count);
  if (count <= 0 || next === position.active) return position;

  const delta =
    explicitStep !== undefined && explicitStep !== 0
      ? explicitStep
      : shortestSignedDelta(next, position.active, count);

  return {
    active: next,
    previous: position.active,
    direction: delta < 0 ? -1 : 1,
    turn: position.turn + delta,
  };
}

export function isEditableTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  const tag = target.tagName;
  return (
    tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT" || target.isContentEditable === true
  );
}

export function canScrollHorizontally(target: EventTarget | null, deltaX: number): boolean {
  let node = target instanceof HTMLElement ? target : null;
  while (node) {
    if (node.scrollWidth > node.clientWidth + 1) {
      const style = window.getComputedStyle(node);
      if (style.overflowX === "auto" || style.overflowX === "scroll") {
        const canRight = deltaX > 0 && node.scrollLeft + node.clientWidth < node.scrollWidth - 1;
        const canLeft = deltaX < 0 && node.scrollLeft > 1;
        if (canRight || canLeft) return true;
      }
    }
    node = node.parentElement;
  }
  return false;
}
