import { ChevronLeft, ChevronRight, X } from "lucide-react";
import { type ReactNode, useCallback, useEffect, useRef, useState } from "react";
import { useI18n } from "@/i18n/useI18n";
import { cn } from "@/shared/lib/cn";
import { useConsoleStore } from "@/store/useConsoleStore";

export interface OrbitalSlideDescriptor {
  id: string;
  index: string;
  shortTitle: string;
  title: string;
  subtitle: string;
  description: string;
  content: ReactNode;
}

export interface OrbitalWorkspaceProps {
  slides: ReadonlyArray<OrbitalSlideDescriptor>;
  topBar?: ReactNode;
  className?: string;
}

export function shortestSignedDelta(target: number, current: number, count: number): number {
  if (count <= 0) return 0;
  let diff = (((target - current) % count) + count) % count;
  if (diff > count / 2) {
    diff -= count;
  }
  return diff;
}

function normalizeIndex(value: number, count: number): number {
  if (count <= 0) return 0;
  return ((Math.round(value) % count) + count) % count;
}

function isEditableTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  const tag = target.tagName;
  return tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT" || target.isContentEditable;
}

function canScrollBoxConsumeWheel(target: EventTarget | null, deltaY: number): boolean {
  let node = target instanceof HTMLElement ? target : null;
  while (node) {
    if (node.classList.contains("scroll-box")) {
      const canScrollDown =
        deltaY > 0 && node.scrollTop + node.clientHeight < node.scrollHeight - 1;
      const canScrollUp = deltaY < 0 && node.scrollTop > 1;
      if (canScrollDown || canScrollUp) {
        return true;
      }
    }
    node = node.parentElement;
  }
  return false;
}

export function OrbitalWorkspace({ slides, topBar, className }: OrbitalWorkspaceProps) {
  const { t } = useI18n();
  const activeSlide = useConsoleStore((s) => s.activeSlide);
  const setActiveSlide = useConsoleStore((s) => s.setActiveSlide);
  const orbitalMode = useConsoleStore((s) => s.orbitalMode);
  const orbitalDepth = useConsoleStore((s) => s.orbitalDepth);
  const mapOpen = useConsoleStore((s) => s.mapOpen);
  const setMapOpen = useConsoleStore((s) => s.setMapOpen);
  const commandPaletteOpen = useConsoleStore((s) => s.commandPaletteOpen);

  const count = slides.length;
  const stageRef = useRef<HTMLDivElement | null>(null);
  const slideRefs = useRef<Array<HTMLDivElement | null>>([]);
  const needleRef = useRef<SVGLineElement | null>(null);

  const camRef = useRef(activeSlide);
  const targetCamRef = useRef(activeSlide);
  const draggingRef = useRef(false);
  const dragStartXRef = useRef(0);
  const dragStartCamRef = useRef(0);
  const wheelLockRef = useRef(0);
  const [orbitLoops, setOrbitLoops] = useState(0);

  const goToShortest = useCallback(
    (targetIndex: number) => {
      if (count <= 0) return;
      const delta = shortestSignedDelta(targetIndex, targetCamRef.current, count);
      targetCamRef.current += delta;
      setActiveSlide(normalizeIndex(targetCamRef.current, count));
    },
    [count, setActiveSlide],
  );

  const stepBy = useCallback(
    (step: number) => {
      if (count <= 0) return;
      targetCamRef.current = Math.round(targetCamRef.current) + step;
      setActiveSlide(normalizeIndex(targetCamRef.current, count));
    },
    [count, setActiveSlide],
  );

  // Sync external store changes (e.g., openServiceInLogs, CommandPalette) into shortest ring arc
  useEffect(() => {
    const currentNorm = normalizeIndex(targetCamRef.current, count);
    if (currentNorm !== activeSlide) {
      const delta = shortestSignedDelta(activeSlide, targetCamRef.current, count);
      targetCamRef.current += delta;
    }
  }, [activeSlide, count]);

  // 60fps requestAnimationFrame modulo ring camera physics
  useEffect(() => {
    let rafId = 0;

    const renderFrame = () => {
      const diff = targetCamRef.current - camRef.current;
      if (Math.abs(diff) > 0.0005) {
        camRef.current += diff * (draggingRef.current ? 0.35 : 0.14);
      } else {
        camRef.current = targetCamRef.current;
      }

      const stageWidth = stageRef.current?.clientWidth ?? window.innerWidth;
      const spacing = Math.min(stageWidth * 0.92, stageWidth - 36);
      const is3d = orbitalDepth === "3d";

      for (let i = 0; i < count; i += 1) {
        const el = slideRefs.current[i];
        if (!el) continue;

        const rel = shortestSignedDelta(i, camRef.current, count);
        const absRel = Math.abs(rel);
        const translateX = rel * spacing;
        const scale = is3d ? Math.max(0.84, 1 - absRel * 0.085) : 1;
        const rotateY = is3d ? Math.max(-24, Math.min(24, -rel * 15)) : 0;
        const translateZ = is3d ? -absRel * 110 : 0;
        const opacity = absRel > 1.45 ? 0 : Math.max(0.18, 1 - absRel * 0.56);

        el.style.transform = `translate3d(${translateX.toFixed(2)}px, 0, ${translateZ.toFixed(1)}px) rotateY(${rotateY.toFixed(2)}deg) scale(${scale.toFixed(4)})`;
        el.style.opacity = opacity.toFixed(3);
        el.style.zIndex = String(Math.round(20 - absRel * 5));
        el.style.pointerEvents = absRel < 0.35 ? "auto" : "none";
      }

      if (needleRef.current && count > 0) {
        const angleDeg = (camRef.current / count) * 360;
        needleRef.current.style.transform = `rotate(${angleDeg.toFixed(2)}deg)`;
      }

      const nextLoops = Math.floor(camRef.current / Math.max(1, count));
      setOrbitLoops((prev) => (prev === nextLoops ? prev : nextLoops));

      rafId = window.requestAnimationFrame(renderFrame);
    };

    rafId = window.requestAnimationFrame(renderFrame);
    return () => window.cancelAnimationFrame(rafId);
  }, [count, orbitalDepth]);

  // Keyboard shortcuts (ArrowLeft/ArrowRight, 1-5, M, Esc)
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (commandPaletteOpen || isEditableTarget(event.target)) return;

      if (event.key === "Escape" && mapOpen) {
        event.preventDefault();
        setMapOpen(false);
        return;
      }

      if (event.key.toLowerCase() === "m" && !event.ctrlKey && !event.metaKey && !event.altKey) {
        event.preventDefault();
        setMapOpen(!mapOpen);
        return;
      }

      if (mapOpen) return;

      if (event.key === "ArrowRight" && !event.altKey && !event.ctrlKey && !event.metaKey) {
        event.preventDefault();
        stepBy(1);
      } else if (event.key === "ArrowLeft" && !event.altKey && !event.ctrlKey && !event.metaKey) {
        event.preventDefault();
        stepBy(-1);
      } else if (!event.ctrlKey && !event.metaKey && !event.altKey) {
        const num = Number.parseInt(event.key, 10);
        if (num >= 1 && num <= count) {
          event.preventDefault();
          goToShortest(num - 1);
        }
      }
    };

    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [commandPaletteOpen, count, goToShortest, mapOpen, setMapOpen, stepBy]);

  // Smart wheel handler respecting .scroll-box
  const handleWheel = useCallback(
    (event: React.WheelEvent<HTMLDivElement>) => {
      if (mapOpen || commandPaletteOpen) return;

      const absX = Math.abs(event.deltaX);
      const absY = Math.abs(event.deltaY);
      const isHorizontalIntent = absX > absY || event.shiftKey;

      if (!isHorizontalIntent && canScrollBoxConsumeWheel(event.target, event.deltaY)) {
        return;
      }

      const rawDelta = absX > absY ? event.deltaX : event.deltaY;
      if (Math.abs(rawDelta) < 4) return;

      if (orbitalMode === "free") {
        targetCamRef.current += rawDelta * 0.0022;
        setActiveSlide(normalizeIndex(targetCamRef.current, count));
      } else {
        const now = performance.now();
        if (now - wheelLockRef.current < 320) return;
        wheelLockRef.current = now;
        stepBy(rawDelta > 0 ? 1 : -1);
      }
    },
    [commandPaletteOpen, count, mapOpen, orbitalMode, setActiveSlide, stepBy],
  );

  // Pointer drag-to-pan on background stage
  const handlePointerDown = (event: React.PointerEvent<HTMLDivElement>) => {
    if (event.button !== 0 || mapOpen || commandPaletteOpen) return;
    if (
      event.target instanceof HTMLElement &&
      event.target.closest("button, input, textarea, select, a, [role='separator'], .scroll-box")
    ) {
      return;
    }
    draggingRef.current = true;
    dragStartXRef.current = event.clientX;
    dragStartCamRef.current = targetCamRef.current;
    event.currentTarget.setPointerCapture(event.pointerId);
  };

  const handlePointerMove = (event: React.PointerEvent<HTMLDivElement>) => {
    if (!draggingRef.current) return;
    const width = stageRef.current?.clientWidth ?? window.innerWidth;
    const dx = event.clientX - dragStartXRef.current;
    targetCamRef.current = dragStartCamRef.current - dx / Math.max(320, width * 0.72);
    setActiveSlide(normalizeIndex(targetCamRef.current, count));
  };

  const handlePointerUp = () => {
    if (!draggingRef.current) return;
    draggingRef.current = false;
    if (orbitalMode === "snap") {
      targetCamRef.current = Math.round(targetCamRef.current);
      setActiveSlide(normalizeIndex(targetCamRef.current, count));
    }
  };

  const activeDescriptor = slides[activeSlide];
  const prevIndex = normalizeIndex(activeSlide - 1, count);
  const nextIndex = normalizeIndex(activeSlide + 1, count);
  const prevSlide = slides[prevIndex];
  const nextSlide = slides[nextIndex];
  const isWrapPrev = activeSlide === 0;
  const isWrapNext = activeSlide === count - 1;

  return (
    <div
      className={cn(
        "relative flex h-screen w-screen flex-col overflow-hidden bg-[var(--bg-void)] text-[var(--fg-primary)]",
        className,
      )}
    >
      {/* Atmospheric backdrop */}
      <div className="atmosphere" aria-hidden="true">
        <div className="nebula-orb nebula-1" />
        <div className="nebula-orb nebula-2" />
        <div className="micro-grid" />
      </div>

      {topBar}

      {/* Main 360° Orbital Stage */}
      <div
        ref={stageRef}
        onWheel={handleWheel}
        onPointerDown={handlePointerDown}
        onPointerMove={handlePointerMove}
        onPointerUp={handlePointerUp}
        onPointerCancel={handlePointerUp}
        className="relative z-10 flex-1 overflow-hidden"
        style={{ perspective: orbitalDepth === "3d" ? "1600px" : "none" }}
      >
        <div
          className="relative h-full w-full"
          style={{ transformStyle: orbitalDepth === "3d" ? "preserve-3d" : "flat" }}
        >
          {slides.map((slide, idx) => {
            const isActive = idx === activeSlide;
            return (
              <section
                key={slide.id}
                ref={(el) => {
                  slideRefs.current[idx] = el as HTMLDivElement | null;
                }}
                aria-hidden={!isActive}
                className={cn(
                  "absolute inset-x-4 top-2.5 bottom-2.5 flex flex-col overflow-hidden rounded-2xl border bg-[var(--bg-canvas)] shadow-2xl transition-colors duration-300",
                  isActive
                    ? "beam-border border-[var(--accent-border)]"
                    : "border-[var(--border-subtle)]",
                )}
              >
                {slide.content}
              </section>
            );
          })}
        </div>

        {/* Left Edge Wing */}
        {prevSlide && (
          <button
            type="button"
            onClick={() => stepBy(-1)}
            className="group absolute top-1/2 left-1.5 z-30 flex -translate-y-1/2 items-center gap-2 rounded-r-xl border border-l-0 border-[var(--border-subtle)] bg-[var(--bg-glass)] px-1.5 py-4 text-[var(--fg-muted)] backdrop-blur-md transition-all hover:border-[var(--accent-border)] hover:px-2.5 hover:text-[var(--fg-primary)]"
            title={t.orbital.prevSlide}
            aria-label={t.orbital.prevSlide}
          >
            <ChevronLeft className="h-4 w-4 shrink-0" />
            <span className="hidden flex-col items-start text-left group-hover:flex">
              <span className="font-mono text-[9.5px] text-[var(--accent)]">
                {isWrapPrev ? t.orbital.wrapToLast : `${prevSlide.index} · ${prevSlide.shortTitle}`}
              </span>
            </span>
          </button>
        )}

        {/* Right Edge Wing */}
        {nextSlide && (
          <button
            type="button"
            onClick={() => stepBy(1)}
            className="group absolute top-1/2 right-1.5 z-30 flex -translate-y-1/2 items-center gap-2 rounded-l-xl border border-r-0 border-[var(--border-subtle)] bg-[var(--bg-glass)] px-1.5 py-4 text-[var(--fg-muted)] backdrop-blur-md transition-all hover:border-[var(--accent-border)] hover:px-2.5 hover:text-[var(--fg-primary)]"
            title={t.orbital.nextSlide}
            aria-label={t.orbital.nextSlide}
          >
            <span className="hidden flex-col items-end text-right group-hover:flex">
              <span className="font-mono text-[9.5px] text-[var(--accent)]">
                {isWrapNext
                  ? t.orbital.wrapToFirst
                  : `${nextSlide.index} · ${nextSlide.shortTitle}`}
              </span>
            </span>
            <ChevronRight className="h-4 w-4 shrink-0" />
          </button>
        )}
      </div>

      {/* Bottom Orbital Compass HUD */}
      <footer className="relative z-30 flex shrink-0 items-center justify-center px-4 pt-1 pb-2.5">
        <div className="glass-strong flex items-center gap-3 rounded-2xl px-3 py-1.5 shadow-lg">
          {/* 46x46 360° SVG Compass Dial */}
          <div className="relative flex h-[46px] w-[46px] shrink-0 items-center justify-center">
            <svg viewBox="0 0 46 46" className="h-[46px] w-[46px]" aria-hidden="true">
              <circle
                cx="23"
                cy="23"
                r="20"
                fill="none"
                stroke="var(--border-default)"
                strokeWidth="1.2"
              />
              {slides.map((slide, idx) => {
                const rad = ((idx / Math.max(1, count)) * 360 - 90) * (Math.PI / 180);
                const x1 = 23 + Math.cos(rad) * 16.5;
                const y1 = 23 + Math.sin(rad) * 16.5;
                const x2 = 23 + Math.cos(rad) * 20;
                const y2 = 23 + Math.sin(rad) * 20;
                return (
                  <line
                    key={slide.id}
                    x1={x1}
                    y1={y1}
                    x2={x2}
                    y2={y2}
                    stroke={idx === activeSlide ? "var(--accent)" : "var(--fg-muted)"}
                    strokeWidth={idx === activeSlide ? 2.2 : 1.2}
                    strokeLinecap="round"
                  />
                );
              })}
              <line
                ref={needleRef}
                x1="23"
                y1="23"
                x2="23"
                y2="6"
                stroke="var(--accent)"
                strokeWidth="2"
                strokeLinecap="round"
                style={{ transformOrigin: "23px 23px" }}
              />
              <circle cx="23" cy="23" r="3" fill="var(--accent)" />
            </svg>
          </div>

          {/* Active slide meta + loop counter */}
          {activeDescriptor && (
            <div className="hidden min-w-[140px] flex-col md:flex">
              <div className="flex items-center gap-1.5">
                <span className="font-mono text-[10.5px] font-bold text-[var(--accent)]">
                  {activeDescriptor.index}
                </span>
                <span className="text-[12px] font-semibold text-[var(--fg-primary)]">
                  {activeDescriptor.title}
                </span>
              </div>
              <span className="font-mono text-[10px] text-[var(--fg-muted)]">
                {t.orbital.loopCount} #{orbitLoops >= 0 ? orbitLoops + 1 : orbitLoops}
              </span>
            </div>
          )}

          {/* Gliding pill rail */}
          <nav className="flex items-center gap-1 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-1">
            {slides.map((slide, idx) => {
              const active = idx === activeSlide;
              return (
                <button
                  key={slide.id}
                  type="button"
                  onClick={() => goToShortest(idx)}
                  className={cn(
                    "flex items-center gap-1.5 rounded-lg px-2.5 py-1 text-[11.5px] font-medium transition-all",
                    active
                      ? "bg-[var(--accent-soft)] text-[var(--fg-primary)] shadow-sm ring-1 ring-[var(--accent-border)]"
                      : "text-[var(--fg-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--fg-primary)]",
                  )}
                >
                  <span className="font-mono text-[10px] text-[var(--accent)]">{slide.index}</span>
                  <span className="hidden sm:inline">{slide.shortTitle}</span>
                </button>
              );
            })}
          </nav>

          {/* Prev / Next step buttons */}
          <div className="flex items-center gap-1">
            <button
              type="button"
              onClick={() => stepBy(-1)}
              className="grid h-7 w-7 place-items-center rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--fg-secondary)] transition-colors hover:border-[var(--border-default)] hover:text-[var(--fg-primary)]"
              title={t.orbital.prevSlide}
              aria-label={t.orbital.prevSlide}
            >
              <ChevronLeft className="h-3.5 w-3.5" />
            </button>
            <button
              type="button"
              onClick={() => stepBy(1)}
              className="grid h-7 w-7 place-items-center rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--fg-secondary)] transition-colors hover:border-[var(--border-default)] hover:text-[var(--fg-primary)]"
              title={t.orbital.nextSlide}
              aria-label={t.orbital.nextSlide}
            >
              <ChevronRight className="h-3.5 w-3.5" />
            </button>
          </div>
        </div>
      </footer>

      {/* Overview Map Modal (M) */}
      {mapOpen && (
        <div
          className="fixed inset-0 z-50 flex items-center justify-center p-4"
          role="dialog"
          aria-modal="true"
          aria-label={t.orbital.mapTitle}
        >
          <button
            type="button"
            aria-label={t.orbital.closeMap}
            onClick={() => setMapOpen(false)}
            className="fixed inset-0 bg-black/60 backdrop-blur-md"
          />
          <div className="glass-strong modal-pop relative z-10 w-full max-w-4xl rounded-2xl p-6 shadow-2xl">
            <div className="mb-5 flex items-start justify-between gap-4">
              <div>
                <h2 className="text-lg font-bold tracking-tight text-[var(--fg-primary)]">
                  {t.orbital.mapTitle}
                </h2>
                <p className="mt-0.5 text-[12.5px] text-[var(--fg-secondary)]">
                  {t.orbital.mapSubtitle}
                </p>
              </div>
              <button
                type="button"
                onClick={() => setMapOpen(false)}
                className="grid h-8 w-8 place-items-center rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--fg-secondary)] hover:text-[var(--fg-primary)]"
                aria-label={t.orbital.closeMap}
              >
                <X className="h-4 w-4" />
              </button>
            </div>

            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3">
              {slides.map((slide, idx) => {
                const isCurrent = idx === activeSlide;
                return (
                  <button
                    key={slide.id}
                    type="button"
                    onClick={() => {
                      goToShortest(idx);
                      setMapOpen(false);
                    }}
                    className={cn(
                      "spotlight-card flex flex-col items-start rounded-xl border p-4 text-left transition-all hover:-translate-y-0.5",
                      isCurrent
                        ? "border-[var(--accent-border)] bg-[var(--accent-soft)]"
                        : "border-[var(--border-subtle)] bg-[var(--bg-surface)] hover:border-[var(--border-default)]",
                    )}
                  >
                    <div className="flex w-full items-center justify-between">
                      <span className="font-mono text-xs font-bold text-[var(--accent)]">
                        {slide.index}
                      </span>
                      {isCurrent && (
                        <span className="rounded-full bg-[var(--accent)] px-2 py-0.5 font-mono text-[9.5px] font-bold text-[var(--accent-on)]">
                          {t.orbital.activeBadge}
                        </span>
                      )}
                    </div>
                    <h3 className="mt-2 text-sm font-semibold text-[var(--fg-primary)]">
                      {slide.title}
                    </h3>
                    <p className="mt-1 text-[11.5px] leading-relaxed text-[var(--fg-secondary)]">
                      {slide.description}
                    </p>
                  </button>
                );
              })}
            </div>

            <p className="mt-4 text-center font-mono text-[11px] text-[var(--fg-muted)]">
              {t.orbital.mapShortcutHint}
            </p>
          </div>
        </div>
      )}
    </div>
  );
}
