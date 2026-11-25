import type { LayoutPreferences } from "../../services/LayoutPreferences.ts";

const MIN_PCT = 22;
const MAX_PCT = 78;
const KEYBOARD_STEP_PCT = 2;

function clampPct(value: number): number {
  if (!Number.isFinite(value)) {
    return 50;
  }
  return Math.round(Math.min(MAX_PCT, Math.max(MIN_PCT, value)) * 10) / 10;
}

function applyRatio(container: HTMLElement, gutter: HTMLElement | null, pct: number): void {
  const clamped = clampPct(pct);
  container.style.setProperty("--split-left", `${clamped}%`);
  if (gutter !== null) {
    gutter.setAttribute("aria-valuenow", String(Math.round(clamped)));
  }
}

export class ResizableSplit {
  public static attach(
    container: HTMLElement,
    splitId: string,
    layout: LayoutPreferences,
    fallbackPct: number,
    signal: AbortSignal,
  ): void {
    const gutter = container.querySelector<HTMLElement>("[data-split-gutter]");
    const initialRatio = layout.getSplitRatio(splitId, fallbackPct);
    applyRatio(container, gutter, initialRatio);

    if (gutter === null) {
      return;
    }

    gutter.setAttribute("role", "separator");
    gutter.setAttribute("aria-orientation", "vertical");
    gutter.setAttribute("aria-valuemin", String(MIN_PCT));
    gutter.setAttribute("aria-valuemax", String(MAX_PCT));

    let dragAbort: AbortController | null = null;

    const cleanupDrag = (): void => {
      dragAbort?.abort();
      dragAbort = null;
      container.classList.remove("is-dragging");
      gutter.classList.remove("is-dragging");
      document.body?.classList.remove("is-resizing");
    };

    signal.addEventListener("abort", cleanupDrag, { once: true });

    gutter.addEventListener(
      "pointerdown",
      (downEvent) => {
        if (downEvent.pointerType === "mouse" && downEvent.button !== 0) {
          return;
        }

        downEvent.preventDefault();
        cleanupDrag();

        const activeDrag = new AbortController();
        dragAbort = activeDrag;

        try {
          gutter.setPointerCapture(downEvent.pointerId);
        } catch {
          // Synthetic or detached pointer events may not support capture
        }

        container.classList.add("is-dragging");
        gutter.classList.add("is-dragging");
        document.body?.classList.add("is-resizing");

        let currentPct = layout.getSplitRatio(splitId, fallbackPct);

        const handleMove = (moveEvent: PointerEvent): void => {
          const rect = container.getBoundingClientRect();
          if (rect.width <= 0) {
            return;
          }

          const rawPct = ((moveEvent.clientX - rect.left) / rect.width) * 100;
          currentPct = clampPct(rawPct);
          applyRatio(container, gutter, currentPct);
        };

        const handleEnd = (endEvent: PointerEvent): void => {
          try {
            if (gutter.hasPointerCapture(endEvent.pointerId)) {
              gutter.releasePointerCapture(endEvent.pointerId);
            }
          } catch {
            // Ignore release errors when pointer is already released
          }

          cleanupDrag();
          layout.setSplitRatio(splitId, currentPct);
        };

        gutter.addEventListener("pointermove", handleMove, { signal: activeDrag.signal });
        gutter.addEventListener("pointerup", handleEnd, { signal: activeDrag.signal });
        gutter.addEventListener("pointercancel", handleEnd, { signal: activeDrag.signal });
      },
      { signal },
    );

    gutter.addEventListener(
      "dblclick",
      (event) => {
        event.preventDefault();
        const resetPct = clampPct(fallbackPct);
        applyRatio(container, gutter, resetPct);
        layout.setSplitRatio(splitId, resetPct);
      },
      { signal },
    );

    gutter.addEventListener(
      "keydown",
      (event) => {
        const current = layout.getSplitRatio(splitId, fallbackPct);
        if (event.key === "ArrowLeft") {
          event.preventDefault();
          const next = clampPct(current - KEYBOARD_STEP_PCT);
          applyRatio(container, gutter, next);
          layout.setSplitRatio(splitId, next);
        } else if (event.key === "ArrowRight") {
          event.preventDefault();
          const next = clampPct(current + KEYBOARD_STEP_PCT);
          applyRatio(container, gutter, next);
          layout.setSplitRatio(splitId, next);
        } else if (event.key === "Home") {
          event.preventDefault();
          const resetPct = clampPct(fallbackPct);
          applyRatio(container, gutter, resetPct);
          layout.setSplitRatio(splitId, resetPct);
        }
      },
      { signal },
    );
  }
}
