import { useEffect, useRef, useState } from "react";

export function easeOutExpo(t: number): number {
  return t >= 1 ? 1 : 1 - 2 ** (-10 * t);
}

export function lerp(a: number, b: number, t: number): number {
  return a + (b - a) * t;
}

export function lerpArray(from: readonly number[], to: readonly number[], t: number): number[] {
  const len = to.length;
  const out: number[] = [];
  for (let i = 0; i < len; i += 1) {
    const a = from[i] ?? from[from.length - 1] ?? 0;
    const b = to[i] ?? to[to.length - 1] ?? 0;
    out.push(lerp(a, b, t));
  }
  return out;
}

export function prefersReducedMotion(): boolean {
  if (typeof window === "undefined" || typeof window.matchMedia !== "function") return false;
  try {
    return window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  } catch {
    return false;
  }
}

export function useMorphNumber(target: number, durationMs = 460): number {
  const [value, setValue] = useState(target);
  const currentRef = useRef(target);

  useEffect(() => {
    const from = currentRef.current;
    if (Math.abs(target - from) < 0.001 || prefersReducedMotion()) {
      currentRef.current = target;
      setValue(target);
      return;
    }

    const start = performance.now();
    let rafId = 0;

    const step = (now: number) => {
      const progress = Math.min(1, (now - start) / durationMs);
      const next = lerp(from, target, easeOutExpo(progress));
      currentRef.current = next;
      setValue(next);
      if (progress < 1) {
        rafId = window.requestAnimationFrame(step);
      }
    };

    rafId = window.requestAnimationFrame(step);
    return () => window.cancelAnimationFrame(rafId);
  }, [durationMs, target]);

  return value;
}

export function useMorphArray(target: readonly number[], durationMs = 480): number[] {
  const [values, setValues] = useState<number[]>(() => [...target]);
  const currentRef = useRef<number[]>([...target]);
  const targetKey = target.join(",");

  useEffect(() => {
    const parsedTarget = targetKey.length > 0 ? targetKey.split(",").map(Number) : [];
    const from = currentRef.current;
    if (prefersReducedMotion()) {
      currentRef.current = parsedTarget;
      setValues(parsedTarget);
      return;
    }
    const start = performance.now();
    let rafId = 0;

    const step = (now: number) => {
      const progress = Math.min(1, (now - start) / durationMs);
      const next = lerpArray(from, parsedTarget, easeOutExpo(progress));
      currentRef.current = next;
      setValues(next);
      if (progress < 1) {
        rafId = window.requestAnimationFrame(step);
      }
    };

    rafId = window.requestAnimationFrame(step);
    return () => window.cancelAnimationFrame(rafId);
  }, [durationMs, targetKey]);

  return values;
}

export interface Point2D {
  x: number;
  y: number;
}

export function buildLinePath(points: readonly Point2D[]): string {
  return points
    .map((p, i) => `${i === 0 ? "M" : "L"} ${p.x.toFixed(2)} ${p.y.toFixed(2)}`)
    .join(" ");
}

export function polarToCartesian(
  cx: number,
  cy: number,
  radius: number,
  angleDeg: number,
): Point2D {
  const rad = ((angleDeg - 90) * Math.PI) / 180;
  return {
    x: cx + radius * Math.cos(rad),
    y: cy + radius * Math.sin(rad),
  };
}

export function describeArc(
  cx: number,
  cy: number,
  radius: number,
  startAngle: number,
  endAngle: number,
): string {
  const clampedEnd = Math.abs(endAngle - startAngle) >= 359.9 ? startAngle + 359.9 : endAngle;
  const start = polarToCartesian(cx, cy, radius, clampedEnd);
  const end = polarToCartesian(cx, cy, radius, startAngle);
  const largeArcFlag = clampedEnd - startAngle <= 180 ? "0" : "1";
  return `M ${start.x.toFixed(2)} ${start.y.toFixed(2)} A ${radius.toFixed(2)} ${radius.toFixed(2)} 0 ${largeArcFlag} 0 ${end.x.toFixed(2)} ${end.y.toFixed(2)}`;
}
