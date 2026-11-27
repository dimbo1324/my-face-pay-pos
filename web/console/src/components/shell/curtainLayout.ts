export type CurtainPane = "first" | "second";

export interface CurtainBounds {
  stagePx: number;
  minFirstPx: number;
  minSecondPx: number;
  minRatio: number;
  maxRatio: number;
}

export interface CurtainDragResult {
  ratio: number;
  collapse: CurtainPane | null;
  snapped: boolean;
}

export const SNAP_CENTER = 50;

const SNAP_THRESHOLD = 1.8;
const COLLAPSE_ZONE_PX = 36;
const FALLBACK_COLLAPSE_PCT = 8;

export function ratioLimits(bounds: CurtainBounds): { lower: number; upper: number } {
  if (bounds.stagePx <= 0) return { lower: bounds.minRatio, upper: bounds.maxRatio };
  return {
    lower: Math.max(bounds.minRatio, (bounds.minFirstPx / bounds.stagePx) * 100),
    upper: Math.min(bounds.maxRatio, 100 - (bounds.minSecondPx / bounds.stagePx) * 100),
  };
}

export function resolveDrag(rawPct: number, bounds: CurtainBounds): CurtainDragResult {
  const { lower, upper } = ratioLimits(bounds);
  if (lower > upper) {
    return {
      ratio: SNAP_CENTER,
      collapse: rawPct < SNAP_CENTER ? "first" : "second",
      snapped: false,
    };
  }

  const zonePct =
    bounds.stagePx > 0 ? (COLLAPSE_ZONE_PX / bounds.stagePx) * 100 : FALLBACK_COLLAPSE_PCT;
  if (rawPct < lower - zonePct) return { ratio: lower, collapse: "first", snapped: false };
  if (rawPct > upper + zonePct) return { ratio: upper, collapse: "second", snapped: false };

  const clamped = Math.min(upper, Math.max(lower, rawPct));
  const snapped =
    Math.abs(clamped - SNAP_CENTER) <= SNAP_THRESHOLD &&
    lower <= SNAP_CENTER &&
    SNAP_CENTER <= upper;
  return { ratio: snapped ? SNAP_CENTER : clamped, collapse: null, snapped };
}

export function autoCollapse(ratio: number, bounds: CurtainBounds): CurtainPane | null {
  if (bounds.stagePx <= 0 || fitsBothPanes(bounds)) return null;
  return ratio < SNAP_CENTER ? "first" : "second";
}

export function restoreRatio(preferred: number, bounds: CurtainBounds): number {
  const { lower, upper } = ratioLimits(bounds);
  if (lower > upper) return SNAP_CENTER;
  return Math.min(upper, Math.max(lower, preferred));
}

export function fitsBothPanes(bounds: CurtainBounds): boolean {
  const { lower, upper } = ratioLimits(bounds);
  return lower <= upper;
}
