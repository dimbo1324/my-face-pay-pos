import { Command } from "cmdk";
import {
  Activity,
  Compass,
  Cpu,
  Globe,
  Maximize2,
  Palette,
  Play,
  Radio,
  Search,
  SplitSquareHorizontal,
  Terminal,
  Trash2,
  Workflow,
} from "lucide-react";
import { useEffect } from "react";
import { PerimeterFrame } from "@/components/scroll/PerimeterFrame";
import { ScrollArea } from "@/components/scroll/ScrollArea";
import { LOCALE_OPTIONS } from "@/i18n";
import { useI18n } from "@/i18n/useI18n";
import { THEME_LIST } from "@/store/preferences";
import {
  SLIDE_CLI,
  SLIDE_FLEET,
  SLIDE_LOGS,
  SLIDE_OVERVIEW,
  SLIDE_PIPELINE,
  useConsoleStore,
} from "@/store/useConsoleStore";

export function CommandPalette() {
  const { t, setLocale } = useI18n();
  const open = useConsoleStore((s) => s.commandPaletteOpen);
  const setOpen = useConsoleStore((s) => s.setCommandPaletteOpen);
  const setActiveSlide = useConsoleStore((s) => s.setActiveSlide);
  const setTheme = useConsoleStore((s) => s.setTheme);
  const setMapOpen = useConsoleStore((s) => s.setMapOpen);
  const toggleMaximized = useConsoleStore((s) => s.toggleMaximized);
  const splitMode = useConsoleStore((s) => s.splitMode);
  const setSplitMode = useConsoleStore((s) => s.setSplitMode);
  const toggleCapture = useConsoleStore((s) => s.toggleCapture);
  const runSimulation = useConsoleStore((s) => s.runSimulation);
  const cliSchema = useConsoleStore((s) => s.cliSchema);
  const openCommandInCli = useConsoleStore((s) => s.openCommandInCli);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        setOpen(!open);
      } else if (event.key === "Escape" && open) {
        event.preventDefault();
        setOpen(false);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [open, setOpen]);

  if (!open) return null;

  const closeAndRun = (fn: () => void) => {
    setOpen(false);
    fn();
  };

  const workspaces = [
    { index: SLIDE_OVERVIEW, label: t.workspaces.overview, icon: Activity },
    { index: SLIDE_LOGS, label: t.workspaces.logs, icon: Radio },
    { index: SLIDE_PIPELINE, label: t.workspaces.pipeline, icon: Workflow },
    { index: SLIDE_FLEET, label: t.workspaces.fleet, icon: Cpu },
    { index: SLIDE_CLI, label: t.workspaces.cli, icon: Terminal },
  ];

  const itemClass =
    "flex cursor-pointer items-center justify-between gap-2 rounded-lg px-2.5 py-2 text-[12.5px] text-[var(--fg-secondary)] outline-none transition-colors data-[selected=true]:bg-[var(--accent-soft)] data-[selected=true]:text-[var(--fg-primary)]";

  return (
    <div
      className="fixed inset-0 z-50 flex items-start justify-center px-4 pt-[12vh]"
      role="dialog"
      aria-modal="true"
      aria-label={t.topbar.commandPalette}
    >
      <button
        type="button"
        aria-label={t.common.close}
        onClick={() => setOpen(false)}
        className="fixed inset-0 bg-black/55 backdrop-blur-sm"
      />
      <PerimeterFrame className="glass-strong modal-pop z-10 w-full max-w-xl overflow-hidden rounded-2xl shadow-2xl">
        <Command className="flex flex-col">
          <div className="flex items-center gap-2.5 border-b border-[var(--border-subtle)] px-3.5 py-3">
            <Search className="h-4 w-4 shrink-0 text-[var(--fg-muted)]" />
            <Command.Input
              autoFocus
              placeholder={t.commandPalette.placeholder}
              className="w-full bg-transparent text-[13.5px] text-[var(--fg-primary)] outline-none placeholder:text-[var(--fg-muted)]"
            />
            <kbd className="font-mono text-[10.5px] text-[var(--fg-muted)]">
              ESC
            </kbd>
          </div>

          <ScrollArea viewportClassName="max-h-[58vh] rounded-b-2xl">
            <Command.List className="p-2">
              <Command.Empty className="py-8 text-center text-[12.5px] text-[var(--fg-muted)]">
                {t.commandPalette.empty}
              </Command.Empty>

              <Command.Group
                heading={t.commandPalette.groups.workspaces}
                className="mb-2 [&_[cmdk-group-heading]]:px-2.5 [&_[cmdk-group-heading]]:py-1 [&_[cmdk-group-heading]]:font-mono [&_[cmdk-group-heading]]:text-[10px] [&_[cmdk-group-heading]]:uppercase [&_[cmdk-group-heading]]:tracking-wider [&_[cmdk-group-heading]]:text-[var(--fg-muted)]"
              >
                {workspaces.map(({ index, label, icon: Icon }) => (
                  <Command.Item
                    key={label.index}
                    value={`${label.index} ${label.title} ${label.shortTitle}`}
                    onSelect={() => closeAndRun(() => setActiveSlide(index))}
                    className={itemClass}
                  >
                    <span className="flex items-center gap-2.5">
                      <Icon className="h-3.5 w-3.5 text-[var(--accent)]" />
                      <span className="font-medium text-[var(--fg-primary)]">{label.title}</span>
                      <span className="hidden text-[11px] text-[var(--fg-muted)] sm:inline">
                        {label.subtitle}
                      </span>
                    </span>
                    <kbd className="font-mono text-[10.5px] text-[var(--fg-muted)]">
                      {index + 1}
                    </kbd>
                  </Command.Item>
                ))}
              </Command.Group>

              <Command.Group
                heading={t.commandPalette.groups.simulations}
                className="mb-2 [&_[cmdk-group-heading]]:px-2.5 [&_[cmdk-group-heading]]:py-1 [&_[cmdk-group-heading]]:font-mono [&_[cmdk-group-heading]]:text-[10px] [&_[cmdk-group-heading]]:uppercase [&_[cmdk-group-heading]]:tracking-wider [&_[cmdk-group-heading]]:text-[var(--fg-muted)]"
              >
                {(
                  [
                    ["happy_payment", t.commandPalette.actions.simHappyPayment],
                    ["spoof_blocked", t.commandPalette.actions.simSpoofBlocked],
                    ["enrollment", t.commandPalette.actions.simEnrollment],
                    ["bank_decline", t.commandPalette.actions.simBankDecline],
                  ] as const
                ).map(([scenario, title]) => (
                  <Command.Item
                    key={scenario}
                    value={`simulate ${scenario} ${title}`}
                    onSelect={() => closeAndRun(() => void runSimulation(scenario))}
                    className={itemClass}
                  >
                    <span className="flex items-center gap-2.5">
                      <Play className="h-3.5 w-3.5 text-[var(--ansi-green)]" />
                      <span>{title}</span>
                    </span>
                    <span className="font-mono text-[10px] text-[var(--fg-muted)]">{scenario}</span>
                  </Command.Item>
                ))}
                <Command.Item
                  value={`clear simulate ${t.commandPalette.actions.simClear}`}
                  onSelect={() => closeAndRun(() => void runSimulation("clear"))}
                  className={itemClass}
                >
                  <span className="flex items-center gap-2.5">
                    <Trash2 className="h-3.5 w-3.5 text-[var(--ansi-red)]" />
                    <span>{t.commandPalette.actions.simClear}</span>
                  </span>
                </Command.Item>
              </Command.Group>

              <Command.Group
                heading={t.commandPalette.groups.system}
                className="mb-2 [&_[cmdk-group-heading]]:px-2.5 [&_[cmdk-group-heading]]:py-1 [&_[cmdk-group-heading]]:font-mono [&_[cmdk-group-heading]]:text-[10px] [&_[cmdk-group-heading]]:uppercase [&_[cmdk-group-heading]]:tracking-wider [&_[cmdk-group-heading]]:text-[var(--fg-muted)]"
              >
                <Command.Item
                  value={t.commandPalette.actions.toggleCapture}
                  onSelect={() => closeAndRun(() => void toggleCapture())}
                  className={itemClass}
                >
                  <span className="flex items-center gap-2.5">
                    <Radio className="h-3.5 w-3.5 text-[var(--accent)]" />
                    <span>{t.commandPalette.actions.toggleCapture}</span>
                  </span>
                </Command.Item>
                <Command.Item
                  value={t.commandPalette.actions.toggleSplitMode}
                  onSelect={() =>
                    closeAndRun(() => {
                      setSplitMode(!splitMode);
                      setActiveSlide(SLIDE_LOGS);
                    })
                  }
                  className={itemClass}
                >
                  <span className="flex items-center gap-2.5">
                    <SplitSquareHorizontal className="h-3.5 w-3.5 text-[var(--accent)]" />
                    <span>{t.commandPalette.actions.toggleSplitMode}</span>
                  </span>
                </Command.Item>
                <Command.Item
                  value={t.commandPalette.actions.openMap}
                  onSelect={() => closeAndRun(() => setMapOpen(true))}
                  className={itemClass}
                >
                  <span className="flex items-center gap-2.5">
                    <Compass className="h-3.5 w-3.5 text-[var(--accent)]" />
                    <span>{t.commandPalette.actions.openMap}</span>
                  </span>
                  <kbd className="font-mono text-[10.5px] text-[var(--fg-muted)]">
                    M
                  </kbd>
                </Command.Item>
                <Command.Item
                  value={`maximize restore fullscreen ${t.commandPalette.actions.toggleMaximize}`}
                  onSelect={() => closeAndRun(toggleMaximized)}
                  className={itemClass}
                >
                  <span className="flex items-center gap-2.5">
                    <Maximize2 className="h-3.5 w-3.5 text-[var(--accent)]" />
                    <span>{t.commandPalette.actions.toggleMaximize}</span>
                  </span>
                  <kbd className="font-mono text-[10.5px] text-[var(--fg-muted)]">
                    F
                  </kbd>
                </Command.Item>
              </Command.Group>

              {cliSchema && cliSchema.commands.length > 0 && (
                <Command.Group
                  heading={t.commandPalette.groups.cli}
                  className="mb-2 [&_[cmdk-group-heading]]:px-2.5 [&_[cmdk-group-heading]]:py-1 [&_[cmdk-group-heading]]:font-mono [&_[cmdk-group-heading]]:text-[10px] [&_[cmdk-group-heading]]:uppercase [&_[cmdk-group-heading]]:tracking-wider [&_[cmdk-group-heading]]:text-[var(--fg-muted)]"
                >
                  {cliSchema.commands.map((cmd) => {
                    const cmdText = cmd.path.join(" ");
                    return (
                      <Command.Item
                        key={cmdText}
                        value={`cli ${cmdText} ${cmd.about}`}
                        onSelect={() => closeAndRun(() => openCommandInCli(cmdText))}
                        className={itemClass}
                      >
                        <span className="flex items-center gap-2.5">
                          <Terminal className="h-3.5 w-3.5 text-[var(--ansi-cyan)]" />
                          <span className="font-mono text-[12px] text-[var(--fg-primary)]">
                            {cmdText}
                          </span>
                          <span className="truncate text-[11px] text-[var(--fg-muted)]">
                            {cmd.about}
                          </span>
                        </span>
                      </Command.Item>
                    );
                  })}
                </Command.Group>
              )}

              <Command.Group
                heading={t.commandPalette.groups.appearance}
                className="mb-2 [&_[cmdk-group-heading]]:px-2.5 [&_[cmdk-group-heading]]:py-1 [&_[cmdk-group-heading]]:font-mono [&_[cmdk-group-heading]]:text-[10px] [&_[cmdk-group-heading]]:uppercase [&_[cmdk-group-heading]]:tracking-wider [&_[cmdk-group-heading]]:text-[var(--fg-muted)]"
              >
                {THEME_LIST.map((themeMeta) => (
                  <Command.Item
                    key={themeMeta.id}
                    value={`theme ${themeMeta.label} ${themeMeta.mode}`}
                    onSelect={() => closeAndRun(() => setTheme(themeMeta.id))}
                    className={itemClass}
                  >
                    <span className="flex items-center gap-2.5">
                      <Palette className="h-3.5 w-3.5 text-[var(--fg-muted)]" />
                      <span>{themeMeta.label}</span>
                    </span>
                    <span className="flex items-center gap-1.5">
                      <span
                        className="theme-swatch h-3 w-3"
                        style={{ backgroundColor: themeMeta.bgSwatch }}
                      />
                      <span
                        className="theme-swatch h-3 w-3"
                        style={{ backgroundColor: themeMeta.accentSwatch }}
                      />
                    </span>
                  </Command.Item>
                ))}
              </Command.Group>

              <Command.Group
                heading={t.commandPalette.groups.language}
                className="[&_[cmdk-group-heading]]:px-2.5 [&_[cmdk-group-heading]]:py-1 [&_[cmdk-group-heading]]:font-mono [&_[cmdk-group-heading]]:text-[10px] [&_[cmdk-group-heading]]:uppercase [&_[cmdk-group-heading]]:tracking-wider [&_[cmdk-group-heading]]:text-[var(--fg-muted)]"
              >
                {LOCALE_OPTIONS.map((opt) => (
                  <Command.Item
                    key={opt.code}
                    value={`language locale ${opt.code} ${opt.label}`}
                    onSelect={() => closeAndRun(() => setLocale(opt.code))}
                    className={itemClass}
                  >
                    <span className="flex items-center gap-2.5">
                      <Globe className="h-3.5 w-3.5 text-[var(--fg-muted)]" />
                      <span>{opt.label}</span>
                    </span>
                    <span className="font-mono text-[10px] text-[var(--fg-muted)]">
                      {opt.shortLabel}
                    </span>
                  </Command.Item>
                ))}
              </Command.Group>
            </Command.List>
          </ScrollArea>
        </Command>
      </PerimeterFrame>
    </div>
  );
}
