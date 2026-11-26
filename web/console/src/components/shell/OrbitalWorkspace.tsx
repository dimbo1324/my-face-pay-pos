import { ChevronLeft, ChevronRight, X } from "lucide-react";
import { type ReactNode, useCallback, useEffect, useRef, useState } from "react";
import { useI18n } from "@/i18n/useI18n";
import { cn } from "@/shared/lib/cn";
import { useConsoleStore } from "@/store/useConsoleStore";
import {
  advanceRing,
  canScrollHorizontally,
  initialRingPosition,
  isEditableTarget,
  normalizeIndex,
  type RingPosition,
} from "./orbitalRing";

export { shortestSignedDelta } from "./orbitalRing";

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

const ARROW_OWNER_SELECTOR =
  "[role='listbox'],[role='tablist'],[role='slider'],[role='grid'],[role='menu'],[role='separator'],.react-flow";

const WHEEL_COOLDOWN_MS = 450;

function slideAnimationClass(isActive: boolean, isLeaving: boolean, direction: number): string {
  if (isActive) return direction > 0 ? "ring-enter-from-right" : "ring-enter-from-left";
  if (isLeaving) return direction > 0 ? "ring-leave-to-left" : "ring-leave-to-right";
  return "";
}

export function OrbitalWorkspace({ slides, topBar, className }: OrbitalWorkspaceProps) {
  const { t } = useI18n();
  const activeSlide = useConsoleStore((s) => s.activeSlide);
  const setActiveSlide = useConsoleStore((s) => s.setActiveSlide);
  const mapOpen = useConsoleStore((s) => s.mapOpen);
  const setMapOpen = useConsoleStore((s) => s.setMapOpen);
  const commandPaletteOpen = useConsoleStore((s) => s.commandPaletteOpen);

  const count = slides.length;
  const [ring, setRing] = useState<RingPosition>(() => initialRingPosition(activeSlide));
  const pendingStepRef = useRef<number | undefined>(undefined);
  const wheelLockRef = useRef(0);

  useEffect(() => {
    const step = pendingStepRef.current;
    pendingStepRef.current = undefined;
    setRing((position) => advanceRing(position, activeSlide, count, step));
  }, [activeSlide, count]);

  const goTo = useCallback(
    (targetIndex: number) => {
      if (count <= 0) return;
      pendingStepRef.current = undefined;
      setActiveSlide(normalizeIndex(targetIndex, count));
    },
    [count, setActiveSlide],
  );

  const stepBy = useCallback(
    (step: number) => {
      if (count <= 0) return;
      pendingStepRef.current = step;
      setActiveSlide(normalizeIndex(activeSlide + step, count));
    },
    [activeSlide, count, setActiveSlide],
  );

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.defaultPrevented || commandPaletteOpen || isEditableTarget(event.target)) return;
      if (event.ctrlKey || event.metaKey || event.altKey) return;

      if (event.key === "Escape" && mapOpen) {
        event.preventDefault();
        setMapOpen(false);
        return;
      }

      if (event.key.toLowerCase() === "m") {
        event.preventDefault();
        setMapOpen(!mapOpen);
        return;
      }

      if (mapOpen) return;

      const ownsArrows =
        event.target instanceof HTMLElement && event.target.closest(ARROW_OWNER_SELECTOR);

      if (event.key === "ArrowRight" && !ownsArrows) {
        event.preventDefault();
        stepBy(1);
      } else if (event.key === "ArrowLeft" && !ownsArrows) {
        event.preventDefault();
        stepBy(-1);
      } else {
        const num = Number.parseInt(event.key, 10);
        if (num >= 1 && num <= count) {
          event.preventDefault();
          goTo(num - 1);
        }
      }
    };

    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [commandPaletteOpen, count, goTo, mapOpen, setMapOpen, stepBy]);

  const handleWheel = useCallback(
    (event: React.WheelEvent<HTMLDivElement>) => {
      if (mapOpen || commandPaletteOpen) return;

      const absX = Math.abs(event.deltaX);
      if (absX < 24 || absX <= Math.abs(event.deltaY) * 1.5) return;
      if (canScrollHorizontally(event.target, event.deltaX)) return;

      const now = performance.now();
      if (now - wheelLockRef.current < WHEEL_COOLDOWN_MS) return;
      wheelLockRef.current = now;
      stepBy(event.deltaX > 0 ? 1 : -1);
    },
    [commandPaletteOpen, mapOpen, stepBy],
  );

  const activeDescriptor = slides[activeSlide];
  const prevSlide = slides[normalizeIndex(activeSlide - 1, count)];
  const nextSlide = slides[normalizeIndex(activeSlide + 1, count)];
  const needleAngle = count > 0 ? (ring.turn / count) * 360 : 0;
  const prevHint =
    activeSlide === 0
      ? t.orbital.wrapToLast
      : prevSlide
        ? `${prevSlide.index} · ${prevSlide.shortTitle}`
        : "";
  const nextHint =
    activeSlide === count - 1
      ? t.orbital.wrapToFirst
      : nextSlide
        ? `${nextSlide.index} · ${nextSlide.shortTitle}`
        : "";

  return (
    <div
      className={cn(
        "relative flex h-screen w-screen flex-col overflow-hidden bg-[var(--bg-void)] text-[var(--fg-primary)]",
        className,
      )}
    >
      <div className="atmosphere" aria-hidden="true">
        <div className="nebula-orb nebula-1" />
        <div className="nebula-orb nebula-2" />
        <div className="micro-grid" />
      </div>

      {topBar}

      <div
        onWheel={handleWheel}
        className="relative z-10 grid min-h-0 flex-1 grid-cols-[2.25rem_minmax(0,1fr)_2.25rem] gap-1.5 px-1.5 pt-2.5 sm:grid-cols-[2.75rem_minmax(0,1fr)_2.75rem]"
      >
        <RingWing
          side="prev"
          label={t.orbital.prevSlide}
          hint={prevHint}
          onClick={() => stepBy(-1)}
        />

        <main
          className="relative min-h-0 min-w-0 overflow-hidden rounded-2xl"
          aria-roledescription="carousel"
          aria-label={activeDescriptor?.title}
        >
          {slides.map((slide, idx) => {
            const isActive = idx === ring.active;
            const isLeaving = idx === ring.previous;
            const visible = isActive || isLeaving;
            return (
              <section
                key={slide.id}
                data-slide-id={slide.id}
                aria-roledescription="slide"
                aria-label={`${slide.index} · ${slide.title}`}
                aria-hidden={!isActive}
                inert={!isActive}
                onAnimationEnd={(event) => {
                  if (isLeaving && event.target === event.currentTarget) {
                    setRing((position) =>
                      position.previous === idx ? { ...position, previous: null } : position,
                    );
                  }
                }}
                className={cn(
                  "absolute inset-0 flex min-h-0 flex-col overflow-hidden rounded-2xl border bg-[var(--bg-canvas)] shadow-2xl",
                  isActive ? "border-[var(--accent-border)]" : "border-[var(--border-subtle)]",
                  ring.previous !== null &&
                    slideAnimationClass(isActive, isLeaving, ring.direction),
                )}
                style={{ visibility: visible ? "visible" : "hidden", zIndex: isActive ? 2 : 1 }}
              >
                {slide.content}
              </section>
            );
          })}
        </main>

        <RingWing
          side="next"
          label={t.orbital.nextSlide}
          hint={nextHint}
          onClick={() => stepBy(1)}
        />
      </div>

      <footer className="relative z-30 flex shrink-0 items-center justify-center px-4 pt-2 pb-2.5">
        <div className="glass-strong flex max-w-full items-center gap-3 rounded-2xl px-3 py-1.5 shadow-lg">
          <div className="relative flex h-[42px] w-[42px] shrink-0 items-center justify-center">
            <svg viewBox="0 0 46 46" className="h-[42px] w-[42px]" aria-hidden="true">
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
                return (
                  <line
                    key={slide.id}
                    x1={23 + Math.cos(rad) * 16.5}
                    y1={23 + Math.sin(rad) * 16.5}
                    x2={23 + Math.cos(rad) * 20}
                    y2={23 + Math.sin(rad) * 20}
                    stroke={idx === activeSlide ? "var(--accent)" : "var(--fg-muted)"}
                    strokeWidth={idx === activeSlide ? 2.2 : 1.2}
                    strokeLinecap="round"
                  />
                );
              })}
              <line
                x1="23"
                y1="23"
                x2="23"
                y2="6"
                stroke="var(--accent)"
                strokeWidth="2"
                strokeLinecap="round"
                className="ring-needle"
                style={{ transform: `rotate(${needleAngle}deg)`, transformOrigin: "23px 23px" }}
              />
              <circle cx="23" cy="23" r="3" fill="var(--accent)" />
            </svg>
          </div>

          {activeDescriptor && (
            <div className="hidden w-[180px] min-w-0 flex-col lg:flex">
              <div className="flex items-center gap-1.5">
                <span className="font-mono text-[10.5px] font-bold text-[var(--accent)]">
                  {activeDescriptor.index}
                </span>
                <span className="truncate text-[12px] font-semibold text-[var(--fg-primary)]">
                  {activeDescriptor.title}
                </span>
              </div>
              <span className="truncate text-[10.5px] text-[var(--fg-muted)]">
                {activeDescriptor.subtitle}
              </span>
            </div>
          )}

          <nav
            aria-label={t.orbital.mapTitle}
            className="flex min-w-0 items-center gap-1 overflow-x-auto rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-1"
          >
            {slides.map((slide, idx) => {
              const active = idx === activeSlide;
              return (
                <button
                  key={slide.id}
                  type="button"
                  onClick={() => goTo(idx)}
                  aria-current={active ? "page" : undefined}
                  title={`${slide.title} (${idx + 1})`}
                  className={cn(
                    "flex shrink-0 items-center gap-1.5 rounded-lg px-2.5 py-1 text-[11.5px] font-medium transition-colors",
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
                      goTo(idx);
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

interface RingWingProps {
  side: "prev" | "next";
  label: string;
  hint: string;
  onClick: () => void;
}

function RingWing({ side, label, hint, onClick }: RingWingProps) {
  const Icon = side === "prev" ? ChevronLeft : ChevronRight;
  return (
    <button
      type="button"
      onClick={onClick}
      title={hint ? `${label}: ${hint}` : label}
      aria-label={label}
      className="group flex min-h-0 flex-col items-center justify-center gap-2 rounded-xl border border-transparent text-[var(--fg-muted)] transition-colors hover:border-[var(--border-subtle)] hover:bg-[var(--bg-glass)] hover:text-[var(--fg-primary)] focus-visible:border-[var(--accent-border)] focus-visible:outline-none"
    >
      <Icon className="h-5 w-5 shrink-0" />
      <span className="hidden font-mono text-[9.5px] text-[var(--accent)] [writing-mode:vertical-rl] group-hover:block">
        {hint}
      </span>
    </button>
  );
}
