import { Globe, Palette, Radio, Sliders, Terminal, X } from "lucide-react";
import { useEffect, useState } from "react";
import { toast } from "sonner";
import { consoleApi } from "@/api/client";
import { PerimeterFrame } from "@/components/scroll/PerimeterFrame";
import { ScrollArea } from "@/components/scroll/ScrollArea";
import { LOCALE_OPTIONS } from "@/i18n";
import { useI18n } from "@/i18n/useI18n";
import { cn } from "@/shared/lib/cn";
import {
  type ConsoleBrand,
  FONT_STACKS,
  type MonoFontId,
  THEME_LIST,
  UI_FONT_STACKS,
  type UiFontId,
} from "@/store/preferences";
import { useConsoleStore } from "@/store/useConsoleStore";

const BRAND_OPTIONS: ReadonlyArray<{ id: ConsoleBrand; label: string; color: string }> = [
  { id: "streampay", label: "StreamPay", color: "#507db9" },
  { id: "teal", label: "Teal", color: "#14b8a6" },
  { id: "emerald", label: "Emerald", color: "#10b981" },
  { id: "cobalt", label: "Cobalt", color: "#3b82f6" },
  { id: "violet", label: "Violet", color: "#8b5cf6" },
];

export function SettingsDrawer() {
  const { locale, t, setLocale } = useI18n();
  const open = useConsoleStore((s) => s.settingsOpen);
  const setOpen = useConsoleStore((s) => s.setSettingsOpen);

  const theme = useConsoleStore((s) => s.theme);
  const brand = useConsoleStore((s) => s.brand);
  const fontSize = useConsoleStore((s) => s.fontSize);
  const monoFont = useConsoleStore((s) => s.monoFont);
  const uiFont = useConsoleStore((s) => s.uiFont);
  const blocksMode = useConsoleStore((s) => s.blocksMode);
  const status = useConsoleStore((s) => s.status);
  const capabilities = useConsoleStore((s) => s.capabilities);

  const setTheme = useConsoleStore((s) => s.setTheme);
  const setBrand = useConsoleStore((s) => s.setBrand);
  const setFontSize = useConsoleStore((s) => s.setFontSize);
  const setMonoFont = useConsoleStore((s) => s.setMonoFont);
  const setUiFont = useConsoleStore((s) => s.setUiFont);
  const setBlocksMode = useConsoleStore((s) => s.setBlocksMode);
  const toggleCapture = useConsoleStore((s) => s.toggleCapture);
  const refreshAll = useConsoleStore((s) => s.refreshAll);

  const [scope, setScope] = useState<"both" | "local" | "docker">("both");
  const [updatingLevel, setUpdatingLevel] = useState(false);

  useEffect(() => {
    if (!open) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        setOpen(false);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [open, setOpen]);

  if (!open) return null;

  const captureEnabled = status?.enabled ?? true;
  const darkThemes = THEME_LIST.filter((item) => item.mode === "dark");
  const lightThemes = THEME_LIST.filter((item) => item.mode === "light");
  const themeRows = Math.max(darkThemes.length, lightThemes.length);

  const applyLogLevel = async (level: "off" | "important" | "all") => {
    setUpdatingLevel(true);
    try {
      await consoleApi.setLogLevel(level, scope);
      await refreshAll();
      toast.success(`Log verbosity (${scope}) → ${level}`);
    } catch (err) {
      toast.error(
        `${t.toasts.errorPrefix}: ${err instanceof Error ? err.message : "Failed to set log level"}`,
      );
    } finally {
      setUpdatingLevel(false);
    }
  };

  return (
    <div
      className="fixed inset-0 z-50 flex justify-end"
      role="dialog"
      aria-modal="true"
      aria-label={t.settings.title}
    >
      <button
        type="button"
        aria-label={t.settings.close}
        onClick={() => setOpen(false)}
        className="fixed inset-0 bg-black/50 backdrop-blur-xs"
      />

      <PerimeterFrame
        as="aside"
        className="glass-strong drawer-slide z-10 flex h-full w-full max-w-lg flex-col border-l border-[var(--border-default)] shadow-2xl"
      >
        <div className="flex items-center justify-between border-b border-[var(--border-subtle)] px-4 py-3">
          <div className="flex items-center gap-2">
            <Sliders className="h-4 w-4 text-[var(--accent)]" />
            <h2 className="text-sm font-bold text-[var(--fg-primary)]">{t.settings.title}</h2>
          </div>
          <button
            type="button"
            onClick={() => setOpen(false)}
            className="grid h-8 w-8 place-items-center rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--fg-secondary)] hover:text-[var(--fg-primary)]"
            aria-label={t.settings.close}
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <ScrollArea className="flex-1" viewportClassName="flex flex-col gap-5 p-4">
          {/* 6 Themes Picker */}
          <section>
            <div className="mb-2 flex items-center gap-1.5 font-mono text-[10.5px] font-semibold uppercase tracking-wider text-[var(--fg-muted)]">
              <Palette className="h-3.5 w-3.5 text-[var(--accent)]" />
              <span>
                {t.settings.theme} ({darkThemes.length} dark · {lightThemes.length} light)
              </span>
            </div>

            <div
              className="grid grid-flow-col grid-cols-2 gap-2"
              style={{ gridTemplateRows: `repeat(${themeRows}, auto)` }}
            >
              {[...darkThemes, ...lightThemes].map((meta) => {
                const active = theme === meta.id;
                return (
                  <button
                    key={meta.id}
                    type="button"
                    onClick={() => {
                      setTheme(meta.id);
                      toast.success(`${t.toasts.themeChanged}: ${meta.label}`);
                    }}
                    className={cn(
                      "flex items-center justify-between rounded-xl border px-3 py-2 text-left text-[11.5px] transition-colors",
                      active
                        ? "border-[var(--accent-border)] bg-[var(--accent-soft)] font-semibold text-[var(--fg-primary)]"
                        : "border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--fg-secondary)] hover:border-[var(--border-default)]",
                    )}
                  >
                    <span>{meta.label}</span>
                    <span className="flex items-center gap-1">
                      <span
                        className="theme-swatch h-3.5 w-3.5"
                        style={{ backgroundColor: meta.bgSwatch }}
                      />
                      <span
                        className="theme-swatch h-3.5 w-3.5"
                        style={{ backgroundColor: meta.accentSwatch }}
                      />
                    </span>
                  </button>
                );
              })}
            </div>
          </section>

          <section>
            <div className="mb-2 font-mono text-[10.5px] font-semibold uppercase tracking-wider text-[var(--fg-muted)]">
              {t.settings.brand}
            </div>
            <div className="grid grid-cols-3 gap-2">
              {BRAND_OPTIONS.map((opt) => (
                <button
                  key={opt.id}
                  type="button"
                  onClick={() => setBrand(opt.id)}
                  className={cn(
                    "flex items-center justify-center gap-2 rounded-lg border py-1.5 text-[11.5px] font-medium",
                    brand === opt.id
                      ? "border-[var(--accent-border)] bg-[var(--accent-soft)] text-[var(--fg-primary)]"
                      : "border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--fg-secondary)]",
                  )}
                >
                  <span
                    className="theme-swatch h-2.5 w-2.5"
                    style={{ backgroundColor: opt.color }}
                  />
                  <span>{opt.label}</span>
                </button>
              ))}
            </div>
          </section>

          {/* Monospace Font + Font Size Slider + Blocks Mode */}
          <section className="flex flex-col gap-3 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3">
            <div className="flex items-center justify-between gap-2">
              <span className="text-[11.5px] font-medium text-[var(--fg-primary)]">
                {t.settings.uiFontFamily}
              </span>
              <select
                value={uiFont}
                onChange={(e) => setUiFont(e.target.value as UiFontId)}
                aria-label={t.settings.uiFontFamily}
                className="h-7 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-input)] px-2 text-[11.5px] text-[var(--fg-primary)]"
              >
                {(Object.keys(UI_FONT_STACKS) as UiFontId[]).map((id) => (
                  <option key={id} value={id} style={{ fontFamily: UI_FONT_STACKS[id].stack }}>
                    {UI_FONT_STACKS[id].label}
                  </option>
                ))}
              </select>
            </div>

            <div className="flex items-center justify-between gap-2">
              <span className="text-[11.5px] font-medium text-[var(--fg-primary)]">
                {t.settings.fontFamily}
              </span>
              <select
                value={monoFont}
                onChange={(e) => setMonoFont(e.target.value as MonoFontId)}
                aria-label={t.settings.fontFamily}
                className="h-7 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-input)] px-2 font-mono text-[11px] text-[var(--fg-primary)]"
              >
                {(Object.keys(FONT_STACKS) as MonoFontId[]).map((id) => (
                  <option key={id} value={id}>
                    {FONT_STACKS[id].label}
                  </option>
                ))}
              </select>
            </div>

            <div className="flex flex-col gap-1">
              <div className="flex items-center justify-between text-[11.5px]">
                <span className="font-medium text-[var(--fg-primary)]">{t.settings.fontSize}</span>
                <span className="font-mono text-[11px] text-[var(--accent)]">{fontSize}px</span>
              </div>
              <input
                type="range"
                min={11.5}
                max={17.5}
                step={0.5}
                value={fontSize}
                onChange={(e) => setFontSize(Number.parseFloat(e.target.value))}
                className="w-full accent-[var(--accent)]"
              />
            </div>

            <label className="flex cursor-pointer items-center justify-between text-[11.5px]">
              <span className="font-medium text-[var(--fg-primary)]">{t.settings.blocksMode}</span>
              <input
                type="checkbox"
                checked={blocksMode}
                onChange={(e) => setBlocksMode(e.target.checked)}
                className="h-4 w-4 accent-[var(--accent)]"
              />
            </label>
          </section>

          {/* 3-Language Selector */}
          <section>
            <div className="mb-2 flex items-center gap-1.5 font-mono text-[10.5px] font-semibold uppercase tracking-wider text-[var(--fg-muted)]">
              <Globe className="h-3.5 w-3.5 text-[var(--accent)]" />
              <span>{t.settings.language}</span>
            </div>
            <div className="grid grid-cols-3 gap-2">
              {LOCALE_OPTIONS.map((opt) => (
                <button
                  key={opt.code}
                  type="button"
                  onClick={() => setLocale(opt.code)}
                  className={cn(
                    "rounded-lg border py-1.5 text-[11.5px] font-medium",
                    locale === opt.code
                      ? "border-[var(--accent-border)] bg-[var(--accent-soft)] text-[var(--accent)]"
                      : "border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--fg-secondary)]",
                  )}
                >
                  {opt.shortLabel} · {opt.label}
                </button>
              ))}
            </div>
          </section>

          {/* Runtime Capture + Log Verbosity */}
          <section className="flex flex-col gap-3 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3">
            <div className="flex items-center justify-between">
              <div className="flex items-center gap-1.5 text-[12px] font-semibold text-[var(--fg-primary)]">
                <Radio className="h-3.5 w-3.5 text-[var(--accent)]" />
                <span>Runtime Log Capture</span>
              </div>
              <button
                type="button"
                onClick={() =>
                  void toggleCapture().then((next) =>
                    toast.success(next ? t.toasts.captureEnabled : t.toasts.capturePaused),
                  )
                }
                className="rounded-lg border px-2.5 py-1 font-mono text-[11px] font-semibold"
                style={{
                  borderColor: captureEnabled ? "var(--accent-border)" : "var(--border-default)",
                  background: captureEnabled ? "var(--accent-soft)" : "var(--bg-card)",
                  color: captureEnabled ? "var(--accent)" : "var(--fg-secondary)",
                }}
              >
                {captureEnabled ? "ON" : "PAUSED"}
              </button>
            </div>

            <div className="border-t border-[var(--border-subtle)] pt-2.5">
              <div className="mb-1.5 flex items-center justify-between text-[11px]">
                <span className="font-medium text-[var(--fg-primary)]">Log Verbosity Control</span>
                <span className="font-mono text-[10px] text-[var(--fg-muted)]">
                  local:{status?.log_level.local ?? "—"} · docker:{status?.log_level.docker ?? "—"}
                </span>
              </div>
              <div className="mb-2 grid grid-cols-3 gap-1">
                {(
                  [
                    ["both", "Local + Docker"],
                    ["local", "Local"],
                    ["docker", "Docker"],
                  ] as const
                ).map(([key, label]) => (
                  <button
                    key={key}
                    type="button"
                    onClick={() => setScope(key)}
                    className={cn(
                      "rounded-md border py-1 text-[10.5px] font-medium",
                      scope === key
                        ? "border-[var(--accent-border)] bg-[var(--accent-soft)] text-[var(--accent)]"
                        : "border-[var(--border-subtle)] bg-[var(--bg-card)] text-[var(--fg-secondary)]",
                    )}
                  >
                    {label}
                  </button>
                ))}
              </div>
              <div className="grid grid-cols-3 gap-1.5">
                {(["off", "important", "all"] as const).map((lvl) => (
                  <button
                    key={lvl}
                    type="button"
                    disabled={updatingLevel}
                    onClick={() => void applyLogLevel(lvl)}
                    className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-card)] py-1 font-mono text-[11px] font-semibold text-[var(--fg-primary)] hover:border-[var(--accent-border)] hover:text-[var(--accent)] disabled:opacity-45"
                  >
                    {lvl}
                  </button>
                ))}
              </div>
            </div>
          </section>

          {/* Registered Parsers */}
          {status && status.parsers.length > 0 && (
            <section>
              <h3 className="mb-2 font-mono text-[10.5px] font-semibold uppercase tracking-wider text-[var(--fg-muted)]">
                Registered Parsers ({status.parsers.length})
              </h3>
              <div className="flex flex-col gap-1">
                {status.parsers.map((p) => (
                  <div
                    key={p.format_id}
                    className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5"
                  >
                    <div className="font-mono text-[11px] font-semibold text-[var(--accent)]">
                      {p.format_id}
                    </div>
                    <div className="text-[11px] text-[var(--fg-secondary)]">{p.description}</div>
                  </div>
                ))}
              </div>
            </section>
          )}

          {/* Live GET /api/v1/capabilities JSON Viewer */}
          <section>
            <div className="mb-2 flex items-center gap-1.5 font-mono text-[10.5px] font-semibold uppercase tracking-wider text-[var(--fg-muted)]">
              <Terminal className="h-3.5 w-3.5 text-[var(--accent)]" />
              <span>GET /api/v1/capabilities</span>
            </div>
            <pre className="overflow-x-auto rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-pane)] p-3 font-mono text-[11px] leading-relaxed text-[var(--fg-primary)]">
              {capabilities ? JSON.stringify(capabilities, null, 2) : "Loading capabilities..."}
            </pre>
          </section>
        </ScrollArea>
      </PerimeterFrame>
    </div>
  );
}
