import { useEffect, useState } from "react";

export const FOCUS_RING =
  "outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] focus-visible:ring-offset-1 focus-visible:ring-offset-[var(--bg-canvas)]";

export const TOOLBAR_CONTROL =
  "h-7 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-input)] px-2 font-mono text-[11px] text-[var(--fg-primary)] focus:border-[var(--accent-border)]";

export const TOOLBAR_BUTTON =
  "inline-flex h-7 items-center gap-1.5 rounded-lg border px-2.5 text-[11px] font-medium transition-colors disabled:cursor-not-allowed disabled:opacity-45";

export const TOOLBAR_BUTTON_IDLE =
  "border-[var(--border-subtle)] bg-[var(--bg-card)] text-[var(--fg-secondary)] hover:border-[var(--border-default)] hover:text-[var(--fg-primary)]";

export const TOOLBAR_BUTTON_ACTIVE =
  "border-[var(--accent-border)] bg-[var(--accent-soft)] text-[var(--accent)]";

const REDUCED_MOTION_QUERY = "(prefers-reduced-motion: reduce)";

export function usePrefersReducedMotion(): boolean {
  const [reduced, setReduced] = useState(() =>
    typeof window !== "undefined" && typeof window.matchMedia === "function"
      ? window.matchMedia(REDUCED_MOTION_QUERY).matches
      : false,
  );

  useEffect(() => {
    if (typeof window.matchMedia !== "function") return;
    const query = window.matchMedia(REDUCED_MOTION_QUERY);
    const onChange = (event: MediaQueryListEvent) => setReduced(event.matches);
    query.addEventListener("change", onChange);
    return () => query.removeEventListener("change", onChange);
  }, []);

  return reduced;
}
