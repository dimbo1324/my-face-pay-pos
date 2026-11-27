import {
  type HTMLAttributes,
  type Ref,
  type RefObject,
  useCallback,
  useId,
  useLayoutEffect,
  useRef,
} from "react";
import { cn } from "@/shared/lib/cn";
import { PerimeterFrame, type PerimeterSink, usePerimeterSink } from "./PerimeterFrame";
import { perimeterState } from "./scrollPerimeter";

export interface ScrollAreaProps extends HTMLAttributes<HTMLDivElement> {
  viewportClassName?: string;
  viewportRef?: Ref<HTMLDivElement>;
  axis?: "y" | "both";
  frame?: boolean;
}

function assignRef<T>(ref: Ref<T> | undefined, value: T | null): void {
  if (typeof ref === "function") ref(value);
  else if (ref) (ref as RefObject<T | null>).current = value;
}

export function useScrollPerimeter(
  viewport: RefObject<HTMLElement | null>,
  sink: PerimeterSink | null,
): void {
  const source = useId();

  useLayoutEffect(() => {
    const host = viewport.current;
    if (!host || !sink) return;
    let frame: number | null = null;

    const measure = () => {
      frame = null;
      sink.report(source, perimeterState(host));
    };

    const schedule = () => {
      if (frame === null) frame = window.requestAnimationFrame(measure);
    };

    measure();
    host.addEventListener("scroll", schedule, { passive: true });
    const resize = typeof ResizeObserver === "function" ? new ResizeObserver(schedule) : null;
    resize?.observe(host);
    const mutation =
      typeof MutationObserver === "function" ? new MutationObserver(schedule) : null;
    mutation?.observe(host, { childList: true, subtree: true });

    return () => {
      host.removeEventListener("scroll", schedule);
      resize?.disconnect();
      mutation?.disconnect();
      if (frame !== null) window.cancelAnimationFrame(frame);
      sink.release(source);
    };
  }, [sink, source, viewport]);
}

function ScrollViewport({
  className,
  viewportClassName,
  viewportRef,
  axis = "y",
  children,
  ...viewportProps
}: Omit<ScrollAreaProps, "frame">) {
  const sink = usePerimeterSink();
  const hostRef = useRef<HTMLDivElement | null>(null);

  const setHost = useCallback(
    (node: HTMLDivElement | null) => {
      hostRef.current = node;
      assignRef(viewportRef, node);
    },
    [viewportRef],
  );

  useScrollPerimeter(hostRef, sink);

  return (
    <div
      ref={setHost}
      {...viewportProps}
      className={cn(
        "scroll-box min-h-0 min-w-0 flex-1",
        axis === "y" ? "overflow-x-hidden overflow-y-auto" : "overflow-auto",
        viewportClassName,
      )}
    >
      {children}
    </div>
  );
}

export function ScrollArea({ className, frame = false, ...props }: ScrollAreaProps) {
  const parent = usePerimeterSink();
  const wrapperClass = cn("relative flex min-h-0 min-w-0 flex-col", className);

  if (parent && !frame) {
    return (
      <div className={wrapperClass}>
        <ScrollViewport {...props} />
      </div>
    );
  }

  return (
    <PerimeterFrame className={wrapperClass}>
      <ScrollViewport {...props} />
    </PerimeterFrame>
  );
}
