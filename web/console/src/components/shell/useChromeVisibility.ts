import { type RefObject, useEffect, useRef, useState } from "react";

export const EDGE_REVEAL_PX = 24;
export const IDLE_HIDE_MS = 2500;
export const PEEK_HIDE_MS = 900;

export interface ChromeVisibilityOptions {
  pinned: boolean;
  maximized: boolean;
  stageRef: RefObject<HTMLElement | null>;
  topRef: RefObject<HTMLElement | null>;
  bottomRef: RefObject<HTMLElement | null>;
}

export interface ChromeVisibility {
  topVisible: boolean;
  bottomVisible: boolean;
}

export interface PointerZone {
  nearTop: boolean;
  nearBottom: boolean;
}

export class ChromeEdgeDetector {
  private readonly edgePx: number;

  constructor(edgePx: number = EDGE_REVEAL_PX) {
    this.edgePx = edgePx;
  }

  zone(pointerY: number, viewportHeight: number, topPx: number, bottomPx: number): PointerZone {
    return {
      nearTop: pointerY <= this.edgePx + topPx,
      nearBottom: pointerY >= viewportHeight - this.edgePx - bottomPx,
    };
  }
}

const detector = new ChromeEdgeDetector();

export function useChromeVisibility({
  pinned,
  maximized,
  stageRef,
  topRef,
  bottomRef,
}: ChromeVisibilityOptions): ChromeVisibility {
  const [concealed, setConcealed] = useState(false);
  const [dockPeek, setDockPeek] = useState(false);
  const nearRef = useRef(false);
  const idleTimer = useRef<number | null>(null);
  const peekTimer = useRef<number | null>(null);

  const topVisible = !maximized && (pinned || !concealed);
  const bottomVisible = maximized ? dockPeek : pinned || !concealed;

  const mode = `${maximized}:${pinned}`;
  const [lastMode, setLastMode] = useState(mode);
  if (lastMode !== mode) {
    setLastMode(mode);
    setConcealed(false);
    setDockPeek(false);
  }

  useEffect(() => {
    const clear = (timer: RefObject<number | null>) => {
      if (timer.current !== null) window.clearTimeout(timer.current);
      timer.current = null;
    };

    const onPointerMove = (event: PointerEvent) => {
      const topPx = topVisible ? (topRef.current?.offsetHeight ?? 0) : 0;
      const bottomPx = bottomVisible ? (bottomRef.current?.offsetHeight ?? 0) : 0;
      const zone = detector.zone(event.clientY, window.innerHeight, topPx, bottomPx);

      if (maximized) {
        nearRef.current = zone.nearBottom;
        if (zone.nearBottom) {
          clear(peekTimer);
          setDockPeek(true);
        } else if (peekTimer.current === null) {
          peekTimer.current = window.setTimeout(() => {
            peekTimer.current = null;
            setDockPeek(false);
          }, PEEK_HIDE_MS);
        }
        return;
      }

      nearRef.current = zone.nearTop || zone.nearBottom;
      if (!pinned && nearRef.current) {
        clear(idleTimer);
        setConcealed(false);
      }
    };

    const onScroll = () => {
      if (pinned || maximized) return;
      clear(idleTimer);
      idleTimer.current = window.setTimeout(() => {
        idleTimer.current = null;
        if (!nearRef.current) setConcealed(true);
      }, IDLE_HIDE_MS);
    };

    const stage = stageRef.current;
    window.addEventListener("pointermove", onPointerMove, { passive: true });
    stage?.addEventListener("scroll", onScroll, { capture: true, passive: true });
    return () => {
      window.removeEventListener("pointermove", onPointerMove);
      stage?.removeEventListener("scroll", onScroll, { capture: true });
      clear(idleTimer);
      clear(peekTimer);
    };
  }, [bottomRef, bottomVisible, maximized, pinned, stageRef, topRef, topVisible]);

  return { topVisible, bottomVisible };
}
