export interface ScrollMetrics {
  scrollTop: number;
  scrollHeight: number;
  clientHeight: number;
}

export interface PerimeterState {
  overflowing: boolean;
  fraction: number;
}

const EDGE_TOLERANCE_PX = 1;

export const PERIMETER_LENGTH = 100;

export const PERIMETER_START_STUB = 1;

export function perimeterState({
  scrollTop,
  scrollHeight,
  clientHeight,
}: ScrollMetrics): PerimeterState {
  const range = scrollHeight - clientHeight;
  if (!Number.isFinite(range) || range <= EDGE_TOLERANCE_PX) {
    return { overflowing: false, fraction: 0 };
  }

  if (range - scrollTop <= EDGE_TOLERANCE_PX) return { overflowing: true, fraction: 1 };
  return { overflowing: true, fraction: Math.min(1, Math.max(0, scrollTop / range)) };
}

export function perimeterDashArray(fraction: number): string {
  const filled = Math.min(
    PERIMETER_LENGTH,
    Math.max(PERIMETER_START_STUB, fraction * PERIMETER_LENGTH),
  );
  return `${filled.toFixed(2)} ${PERIMETER_LENGTH}`;
}

export function perimeterRadius(rawRadius: string, width: number, height: number): number {
  const parsed = Number.parseFloat(rawRadius);
  const radius = Number.isFinite(parsed) ? parsed : 0;
  return Math.max(0, Math.min(radius, width / 2, height / 2));
}
