import {
  Box,
  Compass,
  Layers,
  Moon,
  Pause,
  Play,
  Search,
  Settings,
  ShieldAlert,
  Sun,
  Terminal,
} from "lucide-react";
import { LOCALE_OPTIONS } from "@/i18n";
import { useI18n } from "@/i18n/useI18n";
import { cn } from "@/shared/lib/cn";
import { isDarkTheme } from "@/store/preferences";
import { type ConnectionState, useConsoleStore } from "@/store/useConsoleStore";

export interface TopBarProps {
  className?: string;
  onOpenSettings?: () => void;
}

const CONNECTION_STYLES: Record<
  ConnectionState,
  { dot: string; bg: string; border: string; fg: string; pulse: boolean }
> = {
  live: {
    dot: "var(--status-success)",
    bg: "var(--status-success-bg)",
    border: "var(--status-success-border)",
    fg: "var(--status-success)",
    pulse: true,
  },
  polling: {
    dot: "var(--status-info)",
    bg: "var(--status-info-bg)",
    border: "var(--status-info-border)",
    fg: "var(--status-info)",
    pulse: true,
  },
  paused: {
    dot: "var(--status-warning)",
    bg: "var(--status-warning-bg)",
    border: "var(--status-warning-border)",
    fg: "var(--status-warning)",
    pulse: false,
  },
  offline: {
    dot: "var(--status-danger)",
    bg: "var(--status-danger-bg)",
    border: "var(--status-danger-border)",
    fg: "var(--status-danger)",
    pulse: false,
  },
};

export function TopBar({ className, onOpenSettings }: TopBarProps) {
  const { locale, t, setLocale } = useI18n();
  const theme = useConsoleStore((s) => s.theme);
  const connectionState = useConsoleStore((s) => s.connectionState);
  const status = useConsoleStore((s) => s.status);
  const capabilities = useConsoleStore((s) => s.capabilities);
  const envPreviewMode = useConsoleStore((s) => s.envPreviewMode);
  const orbitalMode = useConsoleStore((s) => s.orbitalMode);
  const orbitalDepth = useConsoleStore((s) => s.orbitalDepth);
  const mapOpen = useConsoleStore((s) => s.mapOpen);

  const toggleDarkLight = useConsoleStore((s) => s.toggleDarkLight);
  const toggleCapture = useConsoleStore((s) => s.toggleCapture);
  const setOrbitalMode = useConsoleStore((s) => s.setOrbitalMode);
  const setOrbitalDepth = useConsoleStore((s) => s.setOrbitalDepth);
  const setMapOpen = useConsoleStore((s) => s.setMapOpen);
  const setCommandPaletteOpen = useConsoleStore((s) => s.setCommandPaletteOpen);
  const setSettingsOpen = useConsoleStore((s) => s.setSettingsOpen);

  const effectiveEnv = capabilities?.mode ?? envPreviewMode;
  const isRemote = effectiveEnv === "remote";
  const captureEnabled = status?.enabled ?? true;
  const dark = isDarkTheme(theme);
  const connVisual = CONNECTION_STYLES[connectionState];

  return (
    <header className={cn("relative z-40 flex w-full shrink-0 flex-col", className)}>
      <div className="env-accent-strip" />

      <div
        className="glass-panel flex h-12 w-full items-center justify-between gap-2 border-x-0 border-t-0 px-3.5"
        style={{ height: "var(--topbar-h)" }}
      >
        {/* Left: Brand emblem + Environment badge + Connection pill */}
        <div className="flex min-w-0 items-center gap-2.5">
          <div
            className="grid h-7 w-7 shrink-0 place-items-center rounded-lg font-mono text-[11px] font-extrabold tracking-tight"
            style={{
              background: "linear-gradient(135deg, var(--accent), var(--accent-2))",
              color: "var(--accent-on)",
              boxShadow: "0 4px 14px -4px var(--accent-glow)",
            }}
          >
            FP
          </div>

          <div className="hidden min-w-0 flex-col sm:flex">
            <span className="truncate text-[12.5px] font-semibold leading-tight tracking-tight text-[var(--fg-primary)]">
              {t.brand.name}
            </span>
            <span className="truncate text-[10px] leading-tight text-[var(--fg-muted)]">
              {t.brand.subtitle}
            </span>
          </div>

          <span
            className="inline-flex items-center gap-1.5 rounded-full px-2 py-0.5 font-mono text-[10px] font-semibold tracking-wide"
            style={{
              background: isRemote ? "var(--env-remote-bg)" : "var(--env-local-bg)",
              border: `1px solid ${isRemote ? "var(--env-remote-bd)" : "var(--env-local-bd)"}`,
              color: isRemote ? "var(--env-remote-fg)" : "var(--env-local-fg)",
            }}
            title={capabilities?.bindAddress ?? (isRemote ? t.env.remoteBadge : t.env.localBadge)}
          >
            {isRemote ? <ShieldAlert className="h-3 w-3" /> : <Terminal className="h-3 w-3" />}
            <span>{isRemote ? t.env.remoteLabel : t.env.localLabel}</span>
          </span>

          <span
            className="inline-flex items-center gap-1.5 rounded-full px-2 py-0.5 font-mono text-[10px] font-semibold"
            style={{
              background: connVisual.bg,
              border: `1px solid ${connVisual.border}`,
              color: connVisual.fg,
            }}
          >
            <span
              className={cn("h-1.5 w-1.5 rounded-full", connVisual.pulse && "pulse-dot")}
              style={{ backgroundColor: connVisual.dot }}
            />
            <span>{t.connection[connectionState]}</span>
          </span>
        </div>

        {/* Center/Right: Controls */}
        <div className="flex items-center gap-1.5">
          {/* Runtime capture toggle */}
          <button
            type="button"
            onClick={() => void toggleCapture()}
            className="inline-flex h-7 items-center gap-1.5 rounded-lg border px-2 text-[11px] font-medium transition-colors"
            style={{
              borderColor: captureEnabled ? "var(--accent-border)" : "var(--border-default)",
              background: captureEnabled ? "var(--accent-soft)" : "var(--bg-surface)",
              color: captureEnabled ? "var(--accent)" : "var(--fg-secondary)",
            }}
            title={captureEnabled ? t.topbar.captureOn : t.topbar.captureOff}
          >
            {captureEnabled ? <Pause className="h-3 w-3" /> : <Play className="h-3 w-3" />}
            <span className="hidden lg:inline">
              {captureEnabled ? t.topbar.captureOn : t.topbar.captureOff}
            </span>
          </button>

          {/* Snap / Free orbital mode */}
          <div className="hidden items-center rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-0.5 md:inline-flex">
            <button
              type="button"
              onClick={() => setOrbitalMode("snap")}
              className={cn(
                "rounded-md px-2 py-0.5 text-[11px] font-medium transition-colors",
                orbitalMode === "snap"
                  ? "bg-[var(--bg-elevated)] text-[var(--fg-primary)]"
                  : "text-[var(--fg-muted)] hover:text-[var(--fg-primary)]",
              )}
            >
              {t.topbar.snap}
            </button>
            <button
              type="button"
              onClick={() => setOrbitalMode("free")}
              className={cn(
                "rounded-md px-2 py-0.5 text-[11px] font-medium transition-colors",
                orbitalMode === "free"
                  ? "bg-[var(--bg-elevated)] text-[var(--fg-primary)]"
                  : "text-[var(--fg-muted)] hover:text-[var(--fg-primary)]",
              )}
            >
              {t.topbar.free}
            </button>
          </div>

          {/* 3D / Flat depth toggle */}
          <button
            type="button"
            onClick={() => setOrbitalDepth(orbitalDepth === "3d" ? "flat" : "3d")}
            className="hidden h-7 items-center gap-1 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 text-[11px] font-medium text-[var(--fg-secondary)] transition-colors hover:border-[var(--border-default)] hover:text-[var(--fg-primary)] md:inline-flex"
            title={orbitalDepth === "3d" ? t.topbar.depth3d : t.topbar.depthFlat}
          >
            {orbitalDepth === "3d" ? (
              <Box className="h-3.5 w-3.5" />
            ) : (
              <Layers className="h-3.5 w-3.5" />
            )}
            <span>{orbitalDepth === "3d" ? t.topbar.depth3d : t.topbar.depthFlat}</span>
          </button>

          {/* Command Palette trigger */}
          <button
            type="button"
            onClick={() => setCommandPaletteOpen(true)}
            className="inline-flex h-7 items-center gap-1.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 text-[11px] font-medium text-[var(--fg-secondary)] transition-colors hover:border-[var(--border-default)] hover:text-[var(--fg-primary)]"
            title={`${t.topbar.commandPalette} (Ctrl+K)`}
          >
            <Search className="h-3 w-3" />
            <span className="hidden xl:inline">{t.topbar.commandPalette}</span>
            <kbd className="rounded border border-[var(--border-default)] bg-[var(--bg-input)] px-1 font-mono text-[9.5px] text-[var(--fg-muted)]">
              ⌘K
            </kbd>
          </button>

          {/* Overview Map trigger */}
          <button
            type="button"
            onClick={() => setMapOpen(!mapOpen)}
            className="inline-flex h-7 items-center gap-1 rounded-lg border px-2 text-[11px] font-medium transition-colors"
            style={{
              borderColor: mapOpen ? "var(--accent-border)" : "var(--border-subtle)",
              background: mapOpen ? "var(--accent-soft)" : "var(--bg-surface)",
              color: mapOpen ? "var(--accent)" : "var(--fg-secondary)",
            }}
            title={`${t.topbar.overviewMap} (M)`}
          >
            <Compass className="h-3.5 w-3.5" />
            <span className="hidden lg:inline">{t.topbar.overviewMap}</span>
            <kbd className="hidden rounded border border-[var(--border-default)] bg-[var(--bg-input)] px-1 font-mono text-[9.5px] text-[var(--fg-muted)] sm:inline">
              M
            </kbd>
          </button>

          {/* 3-language switcher */}
          <fieldset
            className="m-0 inline-flex items-center rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-0.5"
            aria-label={t.topbar.language}
          >
            {LOCALE_OPTIONS.map((opt) => (
              <button
                key={opt.code}
                type="button"
                onClick={() => setLocale(opt.code)}
                className={cn(
                  "rounded-md px-1.5 py-0.5 font-mono text-[10px] font-semibold transition-colors",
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

          {/* Theme quick toggle */}
          <button
            type="button"
            onClick={toggleDarkLight}
            className="inline-flex h-7 w-7 items-center justify-center rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--fg-secondary)] transition-colors hover:border-[var(--border-default)] hover:text-[var(--fg-primary)]"
            title={t.topbar.toggleTheme}
            aria-label={t.topbar.toggleTheme}
          >
            {dark ? <Sun className="h-3.5 w-3.5" /> : <Moon className="h-3.5 w-3.5" />}
          </button>

          {/* Settings trigger */}
          <button
            type="button"
            onClick={() => (onOpenSettings ? onOpenSettings() : setSettingsOpen(true))}
            className="inline-flex h-7 w-7 items-center justify-center rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--fg-secondary)] transition-colors hover:border-[var(--border-default)] hover:text-[var(--fg-primary)]"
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
