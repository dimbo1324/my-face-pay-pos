import { FileText, GitBranch, Radio, SplitSquareHorizontal } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { PerimeterFrame } from "@/components/scroll/PerimeterFrame";
import { SplitPaneCurtain } from "@/components/shell/SplitPaneCurtain";
import { useI18n } from "@/i18n/useI18n";
import { cn } from "@/shared/lib/cn";
import {
  FOCUS_RING,
  TOOLBAR_BUTTON,
  TOOLBAR_BUTTON_ACTIVE,
  TOOLBAR_BUTTON_IDLE,
} from "@/shared/lib/controls";
import { useConsoleStore } from "@/store/useConsoleStore";
import { FilesExplorerView } from "./FilesExplorerView";
import { LogTabsBar } from "./LogTabsBar";
import { LogTerminalPane } from "./LogTerminalPane";
import { TracesWaterfallView } from "./TracesWaterfallView";

type LogsSubView = "terminal" | "traces" | "files";

const SUB_VIEWS: ReadonlyArray<LogsSubView> = ["terminal", "traces", "files"];

export function LogsTracesWorkspace() {
  const { t } = useI18n();
  const [subView, setSubView] = useState<LogsSubView>("terminal");
  const viewRefs = useRef(new Map<LogsSubView, HTMLButtonElement>());

  const tabs = useConsoleStore((s) => s.tabs);
  const activeTabId = useConsoleStore((s) => s.activeTabId);
  const secondaryTabId = useConsoleStore((s) => s.secondaryTabId);
  const splitMode = useConsoleStore((s) => s.splitMode);
  const selectedTraceId = useConsoleStore((s) => s.selectedTraceId);
  const tracesCount = useConsoleStore((s) => s.traces.length);
  const filesCount = useConsoleStore((s) => s.files.length);

  const addTab = useConsoleStore((s) => s.addTab);
  const closeTab = useConsoleStore((s) => s.closeTab);
  const renameTab = useConsoleStore((s) => s.renameTab);
  const setActiveTab = useConsoleStore((s) => s.setActiveTab);
  const setSplitMode = useConsoleStore((s) => s.setSplitMode);
  const updateTabFilter = useConsoleStore((s) => s.updateTabFilter);
  const setSelectedTraceId = useConsoleStore((s) => s.setSelectedTraceId);

  const prevTraceIdRef = useRef<string | null>(selectedTraceId);
  useEffect(() => {
    if (selectedTraceId && selectedTraceId !== prevTraceIdRef.current) {
      setSubView("traces");
    }
    prevTraceIdRef.current = selectedTraceId;
  }, [selectedTraceId]);

  const primaryTab = tabs.find((tab) => tab.id === activeTabId) ?? tabs[0];
  const secondaryTab =
    tabs.find((tab) => tab.id === secondaryTabId && tab.id !== primaryTab?.id) ??
    tabs.find((tab) => tab.id !== primaryTab?.id) ??
    primaryTab;

  const handleOpenTraceFromLogs = (requestId: string) => {
    setSelectedTraceId(requestId);
    setSubView("traces");
  };

  const handleOpenTraceInLogs = (requestId: string) => {
    if (primaryTab) {
      updateTabFilter(primaryTab.id, { requestId });
    }
    setSubView("terminal");
  };

  const handleOpenFileInLogs = (filePath: string) => {
    if (primaryTab) {
      updateTabFilter(primaryTab.id, { file: filePath });
    }
    setSubView("terminal");
  };

  const viewMeta: Record<LogsSubView, { label: string; icon: typeof Radio; count?: number }> = {
    terminal: { label: t.logs.viewTerminal, icon: Radio },
    traces: { label: t.logs.viewTraces, icon: GitBranch, count: tracesCount },
    files: { label: t.logs.viewFiles, icon: FileText, count: filesCount },
  };

  const onViewKeyDown = (event: React.KeyboardEvent<HTMLButtonElement>, index: number) => {
    let next = -1;
    if (event.key === "ArrowRight") next = (index + 1) % SUB_VIEWS.length;
    else if (event.key === "ArrowLeft") next = (index - 1 + SUB_VIEWS.length) % SUB_VIEWS.length;
    else if (event.key === "Home") next = 0;
    else if (event.key === "End") next = SUB_VIEWS.length - 1;
    const view = SUB_VIEWS[next];
    if (!view) return;
    event.preventDefault();
    setSubView(view);
    viewRefs.current.get(view)?.focus();
  };

  const panelId = "logs-subview-panel";

  return (
    <div className="flex h-full min-h-0 flex-col gap-2.5 p-3.5">
      <div className="glass-panel flex flex-wrap items-center justify-between gap-2 rounded-xl px-3 py-2">
        <div
          role="tablist"
          aria-label={t.logs.viewsLabel}
          className="inline-flex items-center rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-0.5"
        >
          {SUB_VIEWS.map((view, index) => {
            const meta = viewMeta[view];
            const Icon = meta.icon;
            const selected = subView === view;
            return (
              <button
                key={view}
                ref={(node) => {
                  if (node) viewRefs.current.set(view, node);
                  else viewRefs.current.delete(view);
                }}
                id={`logs-view-${view}`}
                type="button"
                role="tab"
                aria-selected={selected}
                aria-controls={panelId}
                tabIndex={selected ? 0 : -1}
                onClick={() => setSubView(view)}
                onKeyDown={(e) => onViewKeyDown(e, index)}
                className={cn(
                  "inline-flex items-center gap-1.5 rounded-md px-3 py-1 text-[11.5px] font-medium transition-colors",
                  FOCUS_RING,
                  selected
                    ? "bg-[var(--accent-soft)] text-[var(--accent)]"
                    : "text-[var(--fg-muted)] hover:text-[var(--fg-primary)]",
                )}
              >
                <Icon className="h-3.5 w-3.5" aria-hidden="true" />
                <span>{meta.label}</span>
                {meta.count !== undefined && (
                  <span className="rounded bg-[var(--bg-elevated)] px-1 font-mono text-[10px] text-[var(--fg-secondary)] tabular-nums">
                    {meta.count}
                  </span>
                )}
              </button>
            );
          })}
        </div>

        {subView === "terminal" && primaryTab && (
          <div className="flex min-w-0 flex-wrap items-center gap-1.5">
            <LogTabsBar
              tabs={tabs}
              activeTabId={primaryTab.id}
              onSelect={setActiveTab}
              onClose={closeTab}
              onAdd={() => addTab()}
              onRename={renameTab}
            />
            <button
              type="button"
              aria-pressed={splitMode}
              onClick={() => setSplitMode(!splitMode)}
              className={cn(
                TOOLBAR_BUTTON,
                FOCUS_RING,
                splitMode ? TOOLBAR_BUTTON_ACTIVE : TOOLBAR_BUTTON_IDLE,
              )}
            >
              <SplitSquareHorizontal className="h-3.5 w-3.5" aria-hidden="true" />
              <span>{splitMode ? t.logs.singleView : t.logs.splitView}</span>
            </button>
          </div>
        )}
      </div>

      <div
        id={panelId}
        role="tabpanel"
        aria-labelledby={`logs-view-${subView}`}
        className="min-h-0 flex-1 overflow-hidden"
      >
        {subView === "terminal" &&
          primaryTab &&
          (splitMode && secondaryTab && secondaryTab.id !== primaryTab.id ? (
            <SplitPaneCurtain
              storageKey="facepay.logs.split"
              initialRatio={50}
              minFirstPx={340}
              minSecondPx={340}
              firstLabel={primaryTab.title}
              secondLabel={secondaryTab.title}
              first={<LogTerminalPane tab={primaryTab} onSelectTrace={handleOpenTraceFromLogs} />}
              second={
                <LogTerminalPane tab={secondaryTab} onSelectTrace={handleOpenTraceFromLogs} />
              }
            />
          ) : (
            <PerimeterFrame className="h-full overflow-hidden rounded-xl border border-[var(--border-subtle)]">
              <LogTerminalPane tab={primaryTab} onSelectTrace={handleOpenTraceFromLogs} />
            </PerimeterFrame>
          ))}

        {subView === "traces" && <TracesWaterfallView onOpenInLogs={handleOpenTraceInLogs} />}

        {subView === "files" && <FilesExplorerView onOpenFileInLogs={handleOpenFileInLogs} />}
      </div>
    </div>
  );
}
