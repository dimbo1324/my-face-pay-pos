import {
  createContext,
  type HTMLAttributes,
  type Ref,
  useCallback,
  useContext,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
} from "react";
import { cn } from "@/shared/lib/cn";
import {
  PERIMETER_LENGTH,
  type PerimeterState,
  perimeterDashArray,
  perimeterRadius,
} from "./scrollPerimeter";

const STROKE_WIDTH = 1.5;
const IDLE_STATE: PerimeterState = { overflowing: false, fraction: 0 };

export interface PerimeterSink {
  report: (source: string, state: PerimeterState) => void;
  release: (source: string) => void;
}

const PerimeterContext = createContext<PerimeterSink | null>(null);

export function usePerimeterSink(): PerimeterSink | null {
  return useContext(PerimeterContext);
}

type FrameTag = "div" | "section" | "aside" | "article";

export interface PerimeterFrameProps extends HTMLAttributes<HTMLElement> {
  as?: FrameTag;
  frameRef?: Ref<HTMLElement>;
}

function firstOverflowing(sources: ReadonlyMap<string, PerimeterState>): string | null {
  for (const [key, value] of sources) {
    if (value.overflowing) return key;
  }
  return null;
}

function assignRef<T>(ref: Ref<T> | undefined, value: T | null): void {
  if (typeof ref === "function") ref(value);
  else if (ref) (ref as { current: T | null }).current = value;
}

export function PerimeterFrame({
  as = "div",
  frameRef,
  className,
  children,
  ...rest
}: PerimeterFrameProps) {
  const Tag = as as "div";
  const gradientId = `perimeter-${useId().replace(/[^a-zA-Z0-9_-]/g, "")}`;
  const hostRef = useRef<HTMLElement | null>(null);
  const svgRef = useRef<SVGSVGElement | null>(null);
  const rectRef = useRef<SVGRectElement | null>(null);
  const sourcesRef = useRef(new Map<string, PerimeterState>());
  const activeRef = useRef<string | null>(null);
  const frameRequest = useRef<number | null>(null);

  const paint = useCallback(() => {
    frameRequest.current = null;
    const host = hostRef.current;
    const svg = svgRef.current;
    const rect = rectRef.current;
    if (!host || !svg || !rect) return;

    const active = activeRef.current ? sourcesRef.current.get(activeRef.current) : undefined;
    const state = active ?? IDLE_STATE;
    svg.dataset.overflow = String(state.overflowing);
    if (!state.overflowing) return;

    const style = window.getComputedStyle(host);
    const border = Number.parseFloat(style.borderTopWidth) || 0;
    const width = host.clientWidth;
    const height = host.clientHeight;
    const radius = Math.max(
      0,
      perimeterRadius(style.borderTopLeftRadius, width + border * 2, height + border * 2) - border,
    );
    const inset = STROKE_WIDTH / 2;
    rect.setAttribute("x", String(inset));
    rect.setAttribute("y", String(inset));
    rect.setAttribute("width", String(Math.max(0, width - STROKE_WIDTH)));
    rect.setAttribute("height", String(Math.max(0, height - STROKE_WIDTH)));
    rect.setAttribute("rx", String(Math.max(0, radius - inset)));
    rect.style.strokeDasharray = perimeterDashArray(state.fraction);
  }, []);

  const schedule = useCallback(() => {
    if (frameRequest.current === null) frameRequest.current = window.requestAnimationFrame(paint);
  }, [paint]);

  const sink = useMemo<PerimeterSink>(
    () => ({
      report: (source, state) => {
        const sources = sourcesRef.current;
        const previous = sources.get(source);
        sources.set(source, state);
        const current = activeRef.current ? sources.get(activeRef.current) : undefined;
        const scrolled = previous !== undefined && previous.fraction !== state.fraction;
        if (state.overflowing && (scrolled || !current?.overflowing)) {
          activeRef.current = source;
        } else if (!state.overflowing && activeRef.current === source) {
          activeRef.current = firstOverflowing(sources);
        }
        schedule();
      },
      release: (source) => {
        sourcesRef.current.delete(source);
        if (activeRef.current === source) activeRef.current = firstOverflowing(sourcesRef.current);
        schedule();
      },
    }),
    [schedule],
  );

  useLayoutEffect(() => {
    const host = hostRef.current;
    if (!host) return;
    const resize = typeof ResizeObserver === "function" ? new ResizeObserver(schedule) : null;
    resize?.observe(host);
    host.addEventListener("transitionend", schedule);
    return () => {
      resize?.disconnect();
      host.removeEventListener("transitionend", schedule);
      if (frameRequest.current !== null) window.cancelAnimationFrame(frameRequest.current);
    };
  }, [schedule]);

  const setHost = useCallback(
    (node: HTMLElement | null) => {
      hostRef.current = node;
      assignRef(frameRef, node);
    },
    [frameRef],
  );

  return (
    <Tag ref={setHost} data-perimeter-frame="" className={cn("relative", className)} {...rest}>
      <PerimeterContext.Provider value={sink}>{children}</PerimeterContext.Provider>
      <svg ref={svgRef} className="scroll-perimeter" aria-hidden="true" data-overflow="false">
        <defs>
          <linearGradient id={gradientId} x1="0" y1="0" x2="1" y2="1">
            <stop offset="0%" stopColor="var(--accent)" />
            <stop offset="100%" stopColor="var(--accent-2)" />
          </linearGradient>
        </defs>
        <rect
          ref={rectRef}
          pathLength={PERIMETER_LENGTH}
          stroke={`url(#${gradientId})`}
          strokeDasharray={`0 ${PERIMETER_LENGTH}`}
        />
      </svg>
    </Tag>
  );
}
