import { Plus, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useI18n } from "@/i18n/useI18n";
import { cn } from "@/shared/lib/cn";
import { FOCUS_RING } from "@/shared/lib/controls";
import { type LogTabState, MAX_TAB_TITLE_LENGTH } from "@/store/logFilter";

export interface LogTabsBarProps {
  tabs: ReadonlyArray<LogTabState>;
  activeTabId: string;
  onSelect: (tabId: string) => void;
  onClose: (tabId: string) => void;
  onAdd: () => void;
  onRename: (tabId: string, title: string) => boolean;
}

export function LogTabsBar({
  tabs,
  activeTabId,
  onSelect,
  onClose,
  onAdd,
  onRename,
}: LogTabsBarProps) {
  const { t } = useI18n();
  const [editingId, setEditingId] = useState<string | null>(null);
  const [draft, setDraft] = useState("");
  const tabRefs = useRef(new Map<string, HTMLButtonElement>());
  const inputRef = useRef<HTMLInputElement | null>(null);
  const editingRef = useRef<string | null>(null);

  useEffect(() => {
    if (editingId) {
      inputRef.current?.focus();
      inputRef.current?.select();
    }
  }, [editingId]);

  const startEditing = (tab: LogTabState) => {
    setDraft(tab.title);
    editingRef.current = tab.id;
    setEditingId(tab.id);
  };

  const finishEditing = (commit: boolean) => {
    const id = editingRef.current;
    if (!id) return;
    editingRef.current = null;
    if (commit) onRename(id, draft);
    setEditingId(null);
    window.requestAnimationFrame(() => tabRefs.current.get(id)?.focus());
  };

  const focusTabAt = (index: number) => {
    const tab = tabs[(index + tabs.length) % tabs.length];
    if (!tab) return;
    onSelect(tab.id);
    tabRefs.current.get(tab.id)?.focus();
  };

  const onTabKeyDown = (event: React.KeyboardEvent<HTMLButtonElement>, index: number) => {
    const tab = tabs[index];
    if (!tab) return;
    if (event.key === "ArrowRight") {
      event.preventDefault();
      focusTabAt(index + 1);
    } else if (event.key === "ArrowLeft") {
      event.preventDefault();
      focusTabAt(index - 1);
    } else if (event.key === "Home") {
      event.preventDefault();
      focusTabAt(0);
    } else if (event.key === "End") {
      event.preventDefault();
      focusTabAt(tabs.length - 1);
    } else if (event.key === "F2") {
      event.preventDefault();
      startEditing(tab);
    } else if (event.key === "Delete" && tabs.length > 1) {
      event.preventDefault();
      onClose(tab.id);
    }
  };

  return (
    <div className="flex min-w-0 items-center gap-1">
      <div
        role="tablist"
        aria-label={t.logs.tabsLabel}
        className="scroll-box flex min-w-0 items-center gap-1 overflow-x-auto"
      >
        {tabs.map((tab, index) => {
          const active = tab.id === activeTabId;
          const editing = tab.id === editingId;
          return (
            <div
              key={tab.id}
              className={cn(
                "inline-flex h-7 shrink-0 items-center gap-1 rounded-lg border pr-1 pl-2 text-[11px] transition-colors",
                active
                  ? "border-[var(--accent-border)] bg-[var(--accent-soft)] text-[var(--fg-primary)]"
                  : "border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--fg-secondary)]",
              )}
            >
              {editing ? (
                <input
                  ref={inputRef}
                  aria-label={t.logs.renameInput}
                  value={draft}
                  maxLength={MAX_TAB_TITLE_LENGTH}
                  onChange={(e) => setDraft(e.target.value)}
                  onBlur={() => finishEditing(true)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") {
                      e.preventDefault();
                      finishEditing(true);
                    } else if (e.key === "Escape") {
                      e.preventDefault();
                      e.stopPropagation();
                      finishEditing(false);
                    }
                  }}
                  className="h-5 w-28 rounded border border-[var(--accent-border)] bg-[var(--bg-input)] px-1 font-medium text-[var(--fg-primary)] outline-none"
                />
              ) : (
                <button
                  ref={(node) => {
                    if (node) tabRefs.current.set(tab.id, node);
                    else tabRefs.current.delete(tab.id);
                  }}
                  type="button"
                  role="tab"
                  aria-selected={active}
                  tabIndex={active ? 0 : -1}
                  title={t.logs.renameHint}
                  onClick={() => onSelect(tab.id)}
                  onDoubleClick={() => startEditing(tab)}
                  onKeyDown={(e) => onTabKeyDown(e, index)}
                  className={cn("flex items-center gap-1.5 rounded font-medium", FOCUS_RING)}
                >
                  <span className="max-w-[140px] truncate">{tab.title}</span>
                  {tab.paused && tab.bufferedCount > 0 && (
                    <span className="rounded-full bg-[var(--status-warning-bg)] px-1.5 font-mono text-[9.5px] font-bold text-[var(--status-warning)]">
                      +{tab.bufferedCount}
                    </span>
                  )}
                </button>
              )}
              {tabs.length > 1 && !editing && (
                <button
                  type="button"
                  tabIndex={-1}
                  onClick={() => onClose(tab.id)}
                  className={cn(
                    "rounded p-0.5 text-[var(--fg-muted)] hover:text-[var(--fg-primary)]",
                    FOCUS_RING,
                  )}
                  aria-label={`${t.logs.closeTab}: ${tab.title}`}
                >
                  <X className="h-3 w-3" aria-hidden="true" />
                </button>
              )}
            </div>
          );
        })}
      </div>

      <button
        type="button"
        onClick={onAdd}
        className={cn(
          "inline-flex h-7 shrink-0 items-center gap-1 rounded-lg border border-dashed border-[var(--border-default)] bg-[var(--bg-surface)] px-2 text-[11px] text-[var(--fg-secondary)] hover:border-[var(--accent-border)] hover:text-[var(--accent)]",
          FOCUS_RING,
        )}
      >
        <Plus className="h-3 w-3" aria-hidden="true" />
        <span>{t.logs.newTab}</span>
      </button>
    </div>
  );
}
