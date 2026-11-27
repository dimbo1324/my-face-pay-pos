import { type ReactNode, useEffect, useId, useRef, useState } from "react";
import { cn } from "@/shared/lib/cn";
import { FOCUS_RING } from "@/shared/lib/focusRing";
import {
  buildLinePath,
  describeArc,
  type Point2D,
  polarToCartesian,
  useMorphArray,
  useMorphNumber,
} from "./svgMath";

const NO_VALUE = "—";

export interface KpiSparklineCardProps {
  label: string;
  value: number | null;
  valueText?: string;
  unit?: string;
  decimals?: number;
  caption?: ReactNode;
  series: readonly number[];
  color?: string;
  className?: string;
}

export function KpiSparklineCard({
  label,
  value,
  valueText,
  unit = "",
  decimals = 0,
  caption,
  series,
  color = "var(--accent)",
  className,
}: KpiSparklineCardProps) {
  const gradId = useId();
  const cardRef = useRef<HTMLDivElement | null>(null);
  const hasValue = value !== null && Number.isFinite(value);
  const displayVal = useMorphNumber(hasValue ? value : 0);
  const hasSeries = series.length >= 2;
  const morphedSeries = useMorphArray(hasSeries ? series : []);

  useEffect(() => {
    const el = cardRef.current;
    if (!el) return;
    const onMove = (event: MouseEvent) => {
      const rect = el.getBoundingClientRect();
      el.style.setProperty("--spot-x", `${event.clientX - rect.left}px`);
      el.style.setProperty("--spot-y", `${event.clientY - rect.top}px`);
    };
    el.addEventListener("mousemove", onMove);
    return () => el.removeEventListener("mousemove", onMove);
  }, []);

  const width = 180;
  const height = 40;
  const drawable = hasSeries && morphedSeries.length >= 2;
  const min = drawable ? Math.min(...morphedSeries) : 0;
  const max = drawable ? Math.max(...morphedSeries) : 0;
  const span = Math.max(0.001, max - min);
  const points: Point2D[] = drawable
    ? morphedSeries.map((v, i) => ({
        x: (i / Math.max(1, morphedSeries.length - 1)) * width,
        y: height - 4 - ((v - min) / span) * (height - 10),
      }))
    : [];
  const linePath = buildLinePath(points);
  const areaPath = `${linePath} L ${width} ${height} L 0 ${height} Z`;
  const shownValue = valueText ?? (hasValue ? displayVal.toFixed(decimals) : NO_VALUE);

  return (
    <div
      ref={cardRef}
      className={cn(
        "spotlight-card flex min-w-0 flex-col justify-between rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-card)] p-3",
        className,
      )}
    >
      <span className="truncate text-[11px] font-medium text-[var(--fg-secondary)]" title={label}>
        {label}
      </span>

      <div className="mt-1 flex items-baseline gap-1">
        <span
          className={cn(
            "font-mono text-2xl font-bold tracking-tight",
            hasValue || valueText ? "text-[var(--fg-primary)]" : "text-[var(--fg-muted)]",
          )}
        >
          {shownValue}
        </span>
        {unit && (hasValue || valueText) && (
          <span className="font-mono text-xs text-[var(--fg-muted)]">{unit}</span>
        )}
      </div>

      {caption && (
        <div className="mt-0.5 truncate font-mono text-[10.5px] text-[var(--fg-muted)]">
          {caption}
        </div>
      )}

      <svg
        viewBox={`0 0 ${width} ${height}`}
        className="mt-2 h-10 w-full overflow-visible"
        aria-hidden="true"
        data-empty={drawable ? undefined : "true"}
      >
        {drawable ? (
          <>
            <defs>
              <linearGradient id={gradId} x1="0" y1="0" x2="0" y2="1">
                <stop offset="0%" stopColor={color} stopOpacity="0.32" />
                <stop offset="100%" stopColor={color} stopOpacity="0.01" />
              </linearGradient>
            </defs>
            <path d={areaPath} fill={`url(#${gradId})`} />
            <path d={linePath} fill="none" stroke={color} strokeWidth="2" strokeLinecap="round" />
          </>
        ) : (
          <line
            x1="0"
            y1={height - 4}
            x2={width}
            y2={height - 4}
            stroke="var(--border-default)"
            strokeDasharray="4 4"
          />
        )}
      </svg>
    </div>
  );
}

export interface SplineSeries {
  id: string;
  label: string;
  color: string;
  values: readonly number[];
}

export interface SplineAreaChartProps {
  series: ReadonlyArray<SplineSeries>;
  labels?: ReadonlyArray<string>;
  height?: number;
  ariaLabel: string;
  emptyLabel: string;
  className?: string;
}

export function SplineAreaChart({
  series,
  labels,
  height = 190,
  ariaLabel,
  emptyLabel,
  className,
}: SplineAreaChartProps) {
  const baseId = useId();
  const [hidden, setHidden] = useState<Set<string>>(() => new Set());
  const [hoverIdx, setHoverIdx] = useState<number | null>(null);

  const drawableSeries = series.filter((s) => s.values.length >= 2);
  const visibleSeries = drawableSeries.filter((s) => !hidden.has(s.id));
  const width = 560;
  const padX = 12;
  const padY = 14;
  const plotW = width - padX * 2;
  const plotH = height - padY * 2;

  if (drawableSeries.length === 0) {
    return (
      <div
        className={cn(
          "flex flex-col items-center justify-center gap-2 rounded-lg border border-dashed border-[var(--border-subtle)] px-4 text-center",
          className,
        )}
        style={{ minHeight: height }}
        role="img"
        aria-label={`${ariaLabel}: ${emptyLabel}`}
      >
        <span className="text-[11.5px] text-[var(--fg-muted)]">{emptyLabel}</span>
      </div>
    );
  }

  const pointCount = Math.max(2, ...drawableSeries.map((s) => s.values.length));
  const maxVal = Math.max(1, ...visibleSeries.flatMap((s) => s.values));
  const xAt = (i: number) => padX + (i / Math.max(1, pointCount - 1)) * plotW;
  const yAt = (v: number) => padY + plotH - (v / maxVal) * plotH;

  const toggleSeries = (id: string) => {
    setHidden((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else if (visibleSeries.length > 1) next.add(id);
      return next;
    });
  };

  return (
    <div className={cn("flex flex-col gap-2", className)}>
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex flex-wrap items-center gap-2">
          {drawableSeries.map((s) => {
            const isHidden = hidden.has(s.id);
            return (
              <button
                key={s.id}
                type="button"
                aria-pressed={!isHidden}
                onClick={() => toggleSeries(s.id)}
                className={cn(
                  FOCUS_RING,
                  "inline-flex items-center gap-1.5 rounded-full border px-2 py-0.5 text-[11px] font-medium",
                  isHidden
                    ? "border-[var(--border-subtle)] opacity-45"
                    : "border-[var(--border-default)] bg-[var(--bg-surface)]",
                )}
              >
                <span className="h-2 w-2 rounded-full" style={{ backgroundColor: s.color }} />
                <span className="text-[var(--fg-primary)]">{s.label}</span>
              </button>
            );
          })}
        </div>

        {hoverIdx !== null && (
          <div className="flex items-center gap-2 font-mono text-[10.5px] text-[var(--fg-secondary)]">
            {labels?.[hoverIdx] && (
              <span className="text-[var(--fg-muted)]">{labels[hoverIdx]}</span>
            )}
            {visibleSeries.map((s) => (
              <span key={s.id} style={{ color: s.color }}>
                {s.label}: {Math.round(s.values[hoverIdx] ?? 0)}
              </span>
            ))}
          </div>
        )}
      </div>

      <svg
        viewBox={`0 0 ${width} ${height}`}
        className="w-full overflow-visible"
        role="img"
        aria-label={ariaLabel}
        onMouseLeave={() => setHoverIdx(null)}
        onMouseMove={(event) => {
          const rect = event.currentTarget.getBoundingClientRect();
          const relX = (event.clientX - rect.left) / Math.max(1, rect.width);
          const idx = Math.round(relX * (pointCount - 1));
          setHoverIdx(Math.max(0, Math.min(pointCount - 1, idx)));
        }}
      >
        <title>{ariaLabel}</title>
        <defs>
          {drawableSeries.map((s) => (
            <linearGradient key={s.id} id={`${baseId}-${s.id}`} x1="0" y1="0" x2="0" y2="1">
              <stop offset="0%" stopColor={s.color} stopOpacity="0.28" />
              <stop offset="100%" stopColor={s.color} stopOpacity="0.01" />
            </linearGradient>
          ))}
        </defs>

        {[0, 0.25, 0.5, 0.75, 1].map((t) => {
          const y = padY + plotH * t;
          return (
            <line
              key={t}
              x1={padX}
              y1={y}
              x2={width - padX}
              y2={y}
              stroke="var(--border-subtle)"
              strokeDasharray="3 4"
            />
          );
        })}

        {visibleSeries.map((s) => {
          const pts: Point2D[] = s.values.map((v, i) => ({ x: xAt(i), y: yAt(v) }));
          const line = buildLinePath(pts);
          const lastX = pts[pts.length - 1]?.x ?? padX + plotW;
          const area = `${line} L ${lastX} ${padY + plotH} L ${padX} ${padY + plotH} Z`;
          return (
            <g key={s.id}>
              <path d={area} fill={`url(#${baseId}-${s.id})`} />
              <path d={line} fill="none" stroke={s.color} strokeWidth="2.2" strokeLinecap="round" />
            </g>
          );
        })}

        {hoverIdx !== null && (
          <g>
            <line
              x1={xAt(hoverIdx)}
              y1={padY}
              x2={xAt(hoverIdx)}
              y2={padY + plotH}
              stroke="var(--border-strong)"
              strokeDasharray="3 3"
            />
            {visibleSeries.map((s) => {
              const v = s.values[hoverIdx];
              if (v === undefined) return null;
              return (
                <circle
                  key={s.id}
                  cx={xAt(hoverIdx)}
                  cy={yAt(v)}
                  r="4"
                  fill={s.color}
                  stroke="var(--bg-card)"
                  strokeWidth="2"
                />
              );
            })}
          </g>
        )}
      </svg>
    </div>
  );
}

export interface ConcentricRingItem {
  label: string;
  value: number | null;
  color: string;
}

export interface ConcentricRingsProps {
  rings: ReadonlyArray<ConcentricRingItem>;
  size?: number;
  ariaLabel: string;
  className?: string;
}

function ringValue(value: number | null): number | null {
  return value === null || !Number.isFinite(value) ? null : Math.max(0, Math.min(100, value));
}

export function ConcentricRings({ rings, size = 148, ariaLabel, className }: ConcentricRingsProps) {
  const safeRings = rings.slice(0, 3);
  const morphed = useMorphArray(safeRings.map((r) => ringValue(r.value) ?? 0));
  const cx = size / 2;
  const cy = size / 2;
  const radii = [size * 0.42, size * 0.31, size * 0.2];
  const summary = safeRings
    .map((r) => {
      const v = ringValue(r.value);
      return `${r.label} ${v === null ? NO_VALUE : `${Math.round(v)}%`}`;
    })
    .join(", ");

  return (
    <div className={cn("flex flex-wrap items-center justify-center gap-4", className)}>
      <svg
        width={size}
        height={size}
        viewBox={`0 0 ${size} ${size}`}
        role="img"
        aria-label={`${ariaLabel}: ${summary}`}
        className="shrink-0"
      >
        <title>{`${ariaLabel}: ${summary}`}</title>
        {safeRings.map((ring, idx) => {
          const r = radii[idx] ?? 24;
          const known = ringValue(ring.value) !== null;
          const pct = morphed[idx] ?? 0;
          return (
            <g key={ring.label}>
              <circle
                cx={cx}
                cy={cy}
                r={r}
                fill="none"
                stroke="var(--border-subtle)"
                strokeWidth="8"
                strokeDasharray={known ? undefined : "3 5"}
              />
              {known && pct > 0.5 && (
                <path
                  d={describeArc(cx, cy, r, 0, (pct / 100) * 359.5)}
                  fill="none"
                  stroke={ring.color}
                  strokeWidth="8"
                  strokeLinecap="round"
                />
              )}
            </g>
          );
        })}
      </svg>

      <dl className="flex flex-col gap-1.5">
        {safeRings.map((ring, idx) => {
          const known = ringValue(ring.value) !== null;
          return (
            <div key={ring.label} className="flex items-center gap-2 text-[11.5px]">
              <span
                className="h-2.5 w-2.5 shrink-0 rounded-full"
                style={{ backgroundColor: ring.color }}
              />
              <dt className="text-[var(--fg-secondary)]">{ring.label}</dt>
              <dd
                className={cn(
                  "ml-auto font-mono font-semibold",
                  known ? "text-[var(--fg-primary)]" : "text-[var(--fg-muted)]",
                )}
              >
                {known ? `${Math.round(morphed[idx] ?? 0)}%` : NO_VALUE}
              </dd>
            </div>
          );
        })}
      </dl>
    </div>
  );
}

export interface DonutSegment {
  id: string;
  label: string;
  value: number;
  color: string;
}

export interface DonutChartProps {
  segments: ReadonlyArray<DonutSegment>;
  size?: number;
  centerLabel: string;
  emptyLabel: string;
  className?: string;
}

export function DonutChart({
  segments,
  size = 148,
  centerLabel,
  emptyLabel,
  className,
}: DonutChartProps) {
  const [activeId, setActiveId] = useState<string | null>(null);
  const positive = segments.filter((s) => Number.isFinite(s.value) && s.value > 0);
  const morphed = useMorphArray(positive.map((s) => s.value));
  const rawTotal = positive.reduce((acc, s) => acc + s.value, 0);
  const total = Math.max(
    1,
    morphed.reduce((acc, v) => acc + v, 0),
  );
  const cx = size / 2;
  const cy = size / 2;
  const radius = size * 0.38;

  if (rawTotal <= 0) {
    return (
      <div className={cn("flex items-center justify-center gap-4", className)}>
        <svg
          width={size}
          height={size}
          viewBox={`0 0 ${size} ${size}`}
          role="img"
          aria-label={`${centerLabel}: ${emptyLabel}`}
        >
          <title>{`${centerLabel}: ${emptyLabel}`}</title>
          <circle
            cx={cx}
            cy={cy}
            r={radius}
            fill="none"
            stroke="var(--border-subtle)"
            strokeWidth="13"
            strokeDasharray="3 5"
          />
        </svg>
        <span className="max-w-[160px] text-[11.5px] text-[var(--fg-muted)]">{emptyLabel}</span>
      </div>
    );
  }

  let cursorAngle = 0;
  const arcs = positive.map((seg, idx) => {
    const val = morphed[idx] ?? 0;
    const sweep = (val / total) * 360;
    const startAngle = cursorAngle;
    const endAngle = cursorAngle + Math.max(0.5, sweep - (positive.length > 1 ? 2 : 0));
    cursorAngle += sweep;
    return { seg, startAngle, endAngle };
  });

  const hovered = positive.find((s) => s.id === activeId);
  const share = (value: number) => {
    const pct = (value / rawTotal) * 100;
    return pct > 0 && pct < 1 ? "<1%" : `${Math.round(pct)}%`;
  };

  return (
    <div className={cn("flex flex-wrap items-center justify-center gap-4", className)}>
      <div className="relative shrink-0" style={{ width: size, height: size }}>
        <svg
          width={size}
          height={size}
          viewBox={`0 0 ${size} ${size}`}
          role="img"
          aria-label={centerLabel}
        >
          <title>{centerLabel}</title>
          {arcs.map(({ seg, startAngle, endAngle }) => {
            const isHovered = activeId === seg.id;
            return (
              <path
                key={seg.id}
                d={describeArc(cx, cy, radius, startAngle, endAngle)}
                fill="none"
                stroke={seg.color}
                strokeWidth={isHovered ? 17 : 13}
                strokeLinecap="butt"
                opacity={activeId && !isHovered ? 0.4 : 1}
              />
            );
          })}
        </svg>
        <div className="pointer-events-none absolute inset-0 flex flex-col items-center justify-center text-center">
          <span className="font-mono text-base font-bold text-[var(--fg-primary)]">
            {hovered ? hovered.value : rawTotal}
          </span>
          <span className="max-w-[74px] truncate text-[10px] text-[var(--fg-muted)]">
            {hovered ? hovered.label : centerLabel}
          </span>
        </div>
      </div>

      <ul className="flex flex-col gap-1">
        {positive.map((seg) => {
          const isHovered = activeId === seg.id;
          return (
            <li key={seg.id}>
              <button
                type="button"
                onMouseEnter={() => setActiveId(seg.id)}
                onMouseLeave={() => setActiveId(null)}
                onFocus={() => setActiveId(seg.id)}
                onBlur={() => setActiveId(null)}
                aria-label={`${seg.label}: ${seg.value} (${share(seg.value)})`}
                className={cn(
                  FOCUS_RING,
                  "flex w-full items-center justify-between gap-3 rounded-md px-1.5 py-0.5 text-left text-[11px]",
                  isHovered ? "bg-[var(--bg-hover)]" : "",
                )}
              >
                <span className="flex items-center gap-1.5">
                  <span className="h-2 w-2 rounded-full" style={{ backgroundColor: seg.color }} />
                  <span className="text-[var(--fg-secondary)]">{seg.label}</span>
                </span>
                <span className="font-mono font-semibold text-[var(--fg-primary)]">
                  {share(seg.value)}
                </span>
              </button>
            </li>
          );
        })}
      </ul>
    </div>
  );
}

/* ============================================================================
 * 5. Speedometer Semi-Circle Animated Needle Gauge
 * ========================================================================== */
export interface SpeedometerGaugeProps {
  value: number;
  min?: number;
  max?: number;
  label: string;
  unit?: string;
  className?: string;
}

export function SpeedometerGauge({
  value,
  min = 0,
  max = 100,
  label,
  unit = "",
  className,
}: SpeedometerGaugeProps) {
  const morphed = useMorphNumber(Math.max(min, Math.min(max, value)));
  const pct = (morphed - min) / Math.max(1, max - min);
  const angle = -90 + pct * 180;
  const cx = 100;
  const cy = 96;
  const radius = 74;
  const tip = polarToCartesian(cx, cy, radius - 14, angle);

  return (
    <div className={cn("flex flex-col items-center", className)}>
      <svg viewBox="0 0 200 116" className="w-full max-w-[210px]" role="img" aria-label={label}>
        <title>{label}</title>
        <path
          d={describeArc(cx, cy, radius, -90, 90)}
          fill="none"
          stroke="var(--border-default)"
          strokeWidth="12"
          strokeLinecap="round"
        />
        {pct > 0.01 && (
          <path
            d={describeArc(cx, cy, radius, -90, angle)}
            fill="none"
            stroke={
              pct > 0.85
                ? "var(--status-danger)"
                : pct > 0.65
                  ? "var(--status-warning)"
                  : "var(--accent)"
            }
            strokeWidth="12"
            strokeLinecap="round"
          />
        )}
        <line
          x1={cx}
          y1={cy}
          x2={tip.x}
          y2={tip.y}
          stroke="var(--fg-primary)"
          strokeWidth="2.5"
          strokeLinecap="round"
        />
        <circle cx={cx} cy={cy} r="5" fill="var(--accent)" />
        <text
          x={cx}
          y={cy - 18}
          textAnchor="middle"
          className="fill-[var(--fg-primary)] font-mono text-[18px] font-bold"
        >
          {Math.round(morphed)}
          {unit}
        </text>
        <text x={cx} y={cy + 14} textAnchor="middle" className="fill-[var(--fg-muted)] text-[10px]">
          {label}
        </text>
      </svg>
    </div>
  );
}

/* ============================================================================
 * 6. Activity Heatmap (7x12 Intensity Grid with Hover Tooltip)
 * ========================================================================== */
export interface ActivityHeatmapProps {
  /** 7 rows x 12 columns of intensity values (0..100). */
  matrix: ReadonlyArray<ReadonlyArray<number>>;
  rowLabels?: ReadonlyArray<string>;
  colLabels?: ReadonlyArray<string>;
  className?: string;
}

const DEFAULT_DAYS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const DEFAULT_COLS = ["00", "02", "04", "06", "08", "10", "12", "14", "16", "18", "20", "22"];

export function ActivityHeatmap({
  matrix,
  rowLabels = DEFAULT_DAYS,
  colLabels = DEFAULT_COLS,
  className,
}: ActivityHeatmapProps) {
  const [hovered, setHovered] = useState<{ r: number; c: number; val: number } | null>(null);
  const flat = matrix.flat();
  const maxVal = Math.max(1, ...flat);

  return (
    <div className={cn("flex flex-col gap-2", className)}>
      <div className="flex items-center justify-between text-[11px] text-[var(--fg-muted)]">
        <span>7×12 Activity</span>
        <span className="font-mono text-[var(--fg-primary)]">
          {hovered
            ? `${rowLabels[hovered.r] ?? `R${hovered.r + 1}`} · ${colLabels[hovered.c] ?? `T${hovered.c + 1}`}: ${hovered.val}`
            : "—"}
        </span>
      </div>

      <div className="grid gap-1">
        {matrix.slice(0, 7).map((row, rIdx) => {
          const rowKey = rowLabels[rIdx] ?? `row-${rIdx}`;
          return (
            <div key={rowKey} className="flex items-center gap-1">
              <span className="w-7 shrink-0 font-mono text-[9.5px] text-[var(--fg-muted)]">
                {rowLabels[rIdx] ?? ""}
              </span>
              <div className="grid flex-1 grid-cols-12 gap-1">
                {row.slice(0, 12).map((val, cIdx) => {
                  const colKey = colLabels[cIdx] ?? `col-${cIdx}`;
                  const intensity = Math.max(0.08, Math.min(1, val / maxVal));
                  return (
                    <button
                      key={`${rowKey}-${colKey}`}
                      type="button"
                      aria-label={`${rowKey} ${colKey}: ${val}`}
                      onMouseEnter={() => setHovered({ r: rIdx, c: cIdx, val })}
                      onMouseLeave={() => setHovered(null)}
                      onFocus={() => setHovered({ r: rIdx, c: cIdx, val })}
                      onBlur={() => setHovered(null)}
                      className="h-4 rounded-[3px] border border-transparent transition-transform hover:scale-110 hover:border-[var(--fg-primary)]"
                      style={{
                        backgroundColor: "var(--accent)",
                        opacity: val <= 0 ? 0.08 : intensity,
                      }}
                    />
                  );
                })}
              </div>
            </div>
          );
        })}
      </div>
    </div>
  );
}
