import { FileText, GitBranch, Plus, Radio, SplitSquareHorizontal, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { SplitPaneCurtain } from "@/components/shell/SplitPaneCurtain";
import { useI18n } from "@/i18n/useI18n";
import { cn } from "@/shared/lib/cn";
import { useConsoleStore } from "@/store/useConsoleStore";
import { FilesExplorerView } from "./FilesExplorerView";
import { LogTerminalPane } from "./LogTerminalPane";
import { TracesWaterfallView } from "./TracesWaterfallView";

type LogsSubView = "terminal" | "traces" | "files";

export function LogsTracesWorkspace() {
  const { t } = useI18n();
  const [subView, setSubView] = useState<LogsSubView>("terminal");

  const tabs = useConsoleStore((s) => s.tabs);
  const activeTabId = useConsoleStore((s) => s.activeTabId);
  const secondaryTabId = useConsoleStore((s) => s.secondaryTabId);
  const splitMode = useConsoleStore((s) => s.splitMode);
  const selectedTraceId = useConsoleStore((s) => s.selectedTraceId);
  const tracesCount = useConsoleStore((s) => s.traces.length);
  const filesCount = useConsoleStore((s) => s.files.length);

  const addTab = useConsoleStore((s) => s.addTab);
  const closeTab = useConsoleStore((s) => s.closeTab);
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
    tabs.find((tab) => tab.id === secondaryTabId) ??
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

  return (
    <div className="flex h-full min-h-0 flex-col gap-2.5 p-3.5">
      {/* Workspace Header: Sub-View Segmented Pill + Split Toggle */}
      <div className="glass-panel flex flex-wrap items-center justify-between gap-2 rounded-xl px-3 py-2">
        <div className="inline-flex items-center rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-0.5">
          <button
            type="button"
            onClick={() => setSubView("terminal")}
            className={cn(
              "inline-flex items-center gap-1.5 rounded-md px-3 py-1 text-[11.5px] font-medium transition-colors",
              subView === "terminal"
                ? "bg-[var(--accent-soft)] text-[var(--accent)]"
                : "text-[var(--fg-muted)] hover:text-[var(--fg-primary)]",
            )}
          >
            <Radio className="h-3.5 w-3.5" />
            <span>Log Terminal</span>
          </button>

          <button
            type="button"
            onClick={() => setSubView("traces")}
            className={cn(
              "inline-flex items-center gap-1.5 rounded-md px-3 py-1 text-[11.5px] font-medium transition-colors",
              subView === "traces"
                ? "bg-[var(--accent-soft)] text-[var(--accent)]"
                : "text-[var(--fg-muted)] hover:text-[var(--fg-primary)]",
            )}
          >
            <GitBranch className="h-3.5 w-3.5" />
            <span>Traces &amp; Waterfall</span>
            <span className="rounded bg-[var(--bg-elevated)] px-1 font-mono text-[10px] text-[var(--fg-secondary)]">
              {tracesCount}
            </span>
          </button>

          <button
            type="button"
            onClick={() => setSubView("files")}
            className={cn(
              "inline-flex items-center gap-1.5 rounded-md px-3 py-1 text-[11.5px] font-medium transition-colors",
              subView === "files"
                ? "bg-[var(--accent-soft)] text-[var(--accent)]"
                : "text-[var(--fg-muted)] hover:text-[var(--fg-primary)]",
            )}
          >
            <FileText className="h-3.5 w-3.5" />
            <span>Files Explorer</span>
            <span className="rounded bg-[var(--bg-elevated)] px-1 font-mono text-[10px] text-[var(--fg-secondary)]">
              {filesCount}
            </span>
          </button>
        </div>

        {subView === "terminal" && (
          <div className="flex flex-wrap items-center gap-1.5">
            {/* Multi-tab bar */}
            <div className="flex items-center gap-1">
              {tabs.map((tab) => {
                const active = tab.id === primaryTab?.id;
                return (
                  <div
                    key={tab.id}
                    className={cn(
                      "inline-flex items-center gap-1 rounded-lg border px-2 py-1 text-[11px] transition-colors",
                      active
                        ? "border-[var(--accent-border)] bg-[var(--accent-soft)] text-[var(--fg-primary)]"
                        : "border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--fg-secondary)]",
                    )}
                  >
                    <button
                      type="button"
                      onClick={() => setActiveTab(tab.id)}
                      className="flex items-center gap-1.5 font-medium"
                    >
                      <span>{tab.title}</span>
                      {tab.paused && tab.bufferedCount > 0 && (
                        <span className="rounded-full bg-[var(--status-warning-bg)] px-1.5 font-mono text-[9.5px] font-bold text-[var(--status-warning)]">
                          +{tab.bufferedCount}
                        </span>
                      )}
                    </button>
                    {tabs.length > 1 && (
                      <button
                        type="button"
                        onClick={() => closeTab(tab.id)}
                        className="text-[var(--fg-muted)] hover:text-[var(--fg-primary)]"
                        aria-label={`Close ${tab.title}`}
                      >
                        <X className="h-3 w-3" />
                      </button>
                    )}
                  </div>
                );
              })}

              <button
                type="button"
                onClick={() => addTab()}
                className="inline-flex h-7 items-center gap-1 rounded-lg border border-dashed border-[var(--border-default)] bg-[var(--bg-surface)] px-2 text-[11px] text-[var(--fg-secondary)] hover:border-[var(--accent-border)] hover:text-[var(--accent)]"
                title="New log tab"
              >
                <Plus className="h-3 w-3" />
                <span>New tab</span>
              </button>
            </div>

            <button
              type="button"
              onClick={() => setSplitMode(!splitMode)}
              className={cn(
                "inline-flex h-7 items-center gap-1.5 rounded-lg border px-2.5 text-[11px] font-medium transition-colors",
                splitMode
                  ? "border-[var(--accent-border)] bg-[var(--accent-soft)] text-[var(--accent)]"
                  : "border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--fg-secondary)] hover:text-[var(--fg-primary)]",
              )}
            >
              <SplitSquareHorizontal className="h-3.5 w-3.5" />
              <span>{splitMode ? t.logs.singleView : t.logs.splitView}</span>
            </button>
          </div>
        )}
      </div>

      {/* Active Sub-View */}
      <div className="min-h-0 flex-1 overflow-hidden">
        {subView === "terminal" &&
          primaryTab &&
          (splitMode && secondaryTab ? (
            <SplitPaneCurtain
              storageKey="facepay.logs.split"
              initialRatio={50}
              firstLabel={primaryTab.title}
              secondLabel={secondaryTab.title}
              first={<LogTerminalPane tab={primaryTab} onSelectTrace={handleOpenTraceFromLogs} />}
              second={
                <LogTerminalPane tab={secondaryTab} onSelectTrace={handleOpenTraceFromLogs} />
              }
            />
          ) : (
            <div className="h-full overflow-hidden rounded-xl border border-[var(--border-subtle)]">
              <LogTerminalPane tab={primaryTab} onSelectTrace={handleOpenTraceFromLogs} />
            </div>
          ))}

        {subView === "traces" && <TracesWaterfallView onOpenInLogs={handleOpenTraceInLogs} />}

        {subView === "files" && <FilesExplorerView onOpenFileInLogs={handleOpenFileInLogs} />}
      </div>
    </div>
  );
}
