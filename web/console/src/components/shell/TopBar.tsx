import { Compass, Moon, Pause, Play, Search, Settings, ShieldAlert, Sun } from "lucide-react";
import logoColor from "@/assets/brand/streampay/logo-color.png";
import logoWhite from "@/assets/brand/streampay/logo-white.png";
import { LOCALE_OPTIONS } from "@/i18n";
import { useI18n } from "@/i18n/useI18n";
import { cn } from "@/shared/lib/cn";
import { isDarkTheme } from "@/store/preferences";
import { type ConnectionState, useConsoleStore } from "@/store/useConsoleStore";

export interface TopBarProps {
  className?: string;
  onOpenSettings?: () => void;
}

const CONNECTION_DOT: Record<ConnectionState, { color: string; pulse: boolean }> = {
  live: { color: "var(--status-success)", pulse: true },
  polling: { color: "var(--status-warning)", pulse: false },
  paused: { color: "var(--fg-muted)", pulse: false },
  offline: { color: "var(--status-danger)", pulse: false },
};

const CHROME_BUTTON =
  "inline-flex h-7 items-center gap-1.5 rounded-lg border px-2 text-[11.5px] font-medium transition-colors focus-visible:ring-2 focus-visible:ring-[var(--accent)] focus-visible:outline-none";

const CHROME_IDLE =
  "border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--fg-secondary)] hover:border-[var(--border-default)] hover:text-[var(--fg-primary)]";

const CHROME_ACTIVE = "border-[var(--accent-border)] bg-[var(--accent-soft)] text-[var(--accent)]";

export function TopBar({ className, onOpenSettings }: TopBarProps) {
  const { locale, t, setLocale } = useI18n();
  const theme = useConsoleStore((s) => s.theme);
  const connectionState = useConsoleStore((s) => s.connectionState);
  const status = useConsoleStore((s) => s.status);
  const capabilities = useConsoleStore((s) => s.capabilities);
  const envPreviewMode = useConsoleStore((s) => s.envPreviewMode);
  const mapOpen = useConsoleStore((s) => s.mapOpen);

  const toggleDarkLight = useConsoleStore((s) => s.toggleDarkLight);
  const toggleCapture = useConsoleStore((s) => s.toggleCapture);
  const setMapOpen = useConsoleStore((s) => s.setMapOpen);
  const setCommandPaletteOpen = useConsoleStore((s) => s.setCommandPaletteOpen);
  const setSettingsOpen = useConsoleStore((s) => s.setSettingsOpen);

  const effectiveEnv = capabilities?.mode ?? envPreviewMode;
  const isRemote = effectiveEnv === "remote";
  const captureEnabled = status?.enabled ?? true;
  const dark = isDarkTheme(theme);
  const dot = CONNECTION_DOT[connectionState];
  const envLabel = isRemote ? t.env.remoteLabel : t.env.localLabel;
  const envDetail = capabilities?.bindAddress ?? (isRemote ? t.env.remoteBadge : t.env.localBadge);

  return (
    <header className={cn("relative z-40 flex w-full shrink-0 flex-col", className)}>
      <div className="env-accent-strip" />

      <div
        className="glass-panel flex w-full items-center justify-between gap-3 border-x-0 border-t-0 px-4"
        style={{ height: "var(--topbar-h)" }}
      >
        <div className="flex min-w-0 items-center gap-3 overflow-hidden">
          <img
            src={dark ? logoWhite : logoColor}
            alt="StreamPay"
            className="brand-logo h-5 w-auto shrink-0 select-none"
            draggable={false}
          />
          <span className="hidden h-4 w-px shrink-0 bg-[var(--border-default)] sm:block" />
          <span className="hidden truncate text-[12.5px] font-semibold tracking-tight text-[var(--fg-primary)] sm:inline">
            {t.brand.name}
          </span>

          <output
            className="flex min-w-0 shrink items-center gap-1.5 text-[11.5px] text-[var(--fg-secondary)]"
            title={`${t.connection[connectionState]} · ${envLabel} · ${envDetail}`}
            aria-live="polite"
          >
            <span
              className={cn("h-2 w-2 shrink-0 rounded-full", dot.pulse && "pulse-dot")}
              style={{ backgroundColor: dot.color }}
              aria-hidden="true"
            />
            <span className="truncate">{t.connection[connectionState]}</span>
          </output>

          <span
            className={cn(
              "hidden min-w-0 items-center gap-1 truncate text-[11.5px] md:inline-flex",
              isRemote ? "font-semibold text-[var(--env-remote-fg)]" : "text-[var(--fg-muted)]",
            )}
            title={envDetail}
          >
            {isRemote && <ShieldAlert className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />}
            <span className="truncate">{envLabel}</span>
          </span>
        </div>

        <div className="flex shrink-0 items-center gap-1.5">
          <button
            type="button"
            onClick={() => void toggleCapture()}
            className={cn(CHROME_BUTTON, captureEnabled ? CHROME_ACTIVE : CHROME_IDLE)}
            title={captureEnabled ? t.topbar.captureOn : t.topbar.captureOff}
            aria-pressed={captureEnabled}
          >
            {captureEnabled ? <Pause className="h-3 w-3" /> : <Play className="h-3 w-3" />}
            <span className="hidden lg:inline">
              {captureEnabled ? t.topbar.captureOn : t.topbar.captureOff}
            </span>
          </button>

          <button
            type="button"
            onClick={() => setCommandPaletteOpen(true)}
            className={cn(CHROME_BUTTON, CHROME_IDLE)}
            title={`${t.topbar.commandPalette} (Ctrl+K)`}
          >
            <Search className="h-3.5 w-3.5" />
            <span className="hidden md:inline">{t.topbar.commandPalette}</span>
          </button>

          <button
            type="button"
            onClick={() => setMapOpen(!mapOpen)}
            className={cn(CHROME_BUTTON, mapOpen ? CHROME_ACTIVE : CHROME_IDLE)}
            title={`${t.topbar.overviewMap} (M)`}
            aria-pressed={mapOpen}
          >
            <Compass className="h-3.5 w-3.5" />
            <span className="hidden md:inline">{t.topbar.overviewMap}</span>
          </button>

          <fieldset
            className="m-0 inline-flex h-7 items-center rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-0.5"
            aria-label={t.topbar.language}
          >
            {LOCALE_OPTIONS.map((opt) => (
              <button
                key={opt.code}
                type="button"
                onClick={() => setLocale(opt.code)}
                aria-pressed={locale === opt.code}
                className={cn(
                  "h-full rounded-md px-2 text-[11px] font-semibold transition-colors",
                  locale === opt.code
                    ? "bg-[var(--bg-elevated)] text-[var(--accent)]"
                    : "text-[var(--fg-muted)] hover:text-[var(--fg-primary)]",
                )}
                title={opt.label}
              >
                {opt.shortLabel}
              </button>
            ))}
          </fieldset>

          <button
            type="button"
            onClick={toggleDarkLight}
            className={cn(CHROME_BUTTON, CHROME_IDLE, "w-7 justify-center px-0")}
            title={t.topbar.toggleTheme}
            aria-label={t.topbar.toggleTheme}
          >
            {dark ? <Sun className="h-3.5 w-3.5" /> : <Moon className="h-3.5 w-3.5" />}
          </button>

          <button
            type="button"
            onClick={() => (onOpenSettings ? onOpenSettings() : setSettingsOpen(true))}
            className={cn(CHROME_BUTTON, CHROME_IDLE, "w-7 justify-center px-0")}
            title={t.topbar.settings}
            aria-label={t.topbar.settings}
          >
            <Settings className="h-3.5 w-3.5" />
          </button>
        </div>
      </div>
    </header>
  );
}
