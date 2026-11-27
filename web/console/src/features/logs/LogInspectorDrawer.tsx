import { Copy, FileCode2, Filter, GitBranch, Server, Star, X } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import type { HighlighterCore } from "shiki/core";
import { toast } from "sonner";
import { PerimeterFrame } from "@/components/scroll/PerimeterFrame";
import { ScrollArea } from "@/components/scroll/ScrollArea";
import { useI18n } from "@/i18n/useI18n";
import { cn } from "@/shared/lib/cn";
import { FOCUS_RING } from "@/shared/lib/controls";
import { isDarkTheme } from "@/store/preferences";
import { useConsoleStore } from "@/store/useConsoleStore";

let jsonHighlighterPromise: Promise<HighlighterCore> | null = null;

function getJsonHighlighter(): Promise<HighlighterCore> {
  if (!jsonHighlighterPromise) {
    jsonHighlighterPromise = Promise.all([
      import("shiki/core"),
      import("shiki/engine/javascript"),
      import("shiki/langs/json.mjs"),
      import("shiki/themes/github-dark-default.mjs"),
      import("shiki/themes/github-light-default.mjs"),
    ]).then(([core, jsEngine, jsonLang, darkTheme, lightTheme]) =>
      core.createHighlighterCore({
        engine: jsEngine.createJavaScriptRegexEngine(),
        langs: [jsonLang.default],
        themes: [darkTheme.default, lightTheme.default],
      }),
    );
  }
  return jsonHighlighterPromise;
}

export function LogInspectorDrawer() {
  const { t } = useI18n();
  const entry = useConsoleStore((s) => s.inspectedEntry);
  const theme = useConsoleStore((s) => s.theme);
  const bookmarks = useConsoleStore((s) => s.bookmarks);
  const activeTabId = useConsoleStore((s) => s.activeTabId);

  const setInspectedEntry = useConsoleStore((s) => s.setInspectedEntry);
  const toggleBookmark = useConsoleStore((s) => s.toggleBookmark);
  const openTraceInTraces = useConsoleStore((s) => s.openTraceInTraces);
  const openServiceInLogs = useConsoleStore((s) => s.openServiceInLogs);
  const openFileInLogs = useConsoleStore((s) => s.openFileInLogs);
  const updateTabFilter = useConsoleStore((s) => s.updateTabFilter);

  const [highlightedHtml, setHighlightedHtml] = useState<string | null>(null);
  const closeButtonRef = useRef<HTMLButtonElement | null>(null);
  const returnFocusRef = useRef<HTMLElement | null>(null);
  const hasEntry = entry !== null;

  useEffect(() => {
    if (!hasEntry) return;
    returnFocusRef.current =
      document.activeElement instanceof HTMLElement ? document.activeElement : null;
    closeButtonRef.current?.focus();
    return () => {
      returnFocusRef.current?.focus({ preventScroll: true });
    };
  }, [hasEntry]);

  const rawJson = useMemo(() => (entry ? JSON.stringify(entry, null, 2) : ""), [entry]);

  useEffect(() => {
    if (!entry) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        setInspectedEntry(null);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [entry, setInspectedEntry]);

  useEffect(() => {
    if (!rawJson) {
      setHighlightedHtml(null);
      return;
    }
    let cancelled = false;
    setHighlightedHtml(null);
    const shikiTheme = isDarkTheme(theme) ? "github-dark-default" : "github-light-default";

    void getJsonHighlighter()
      .then((highlighter) =>
        highlighter.codeToHtml(rawJson, {
          lang: "json",
          theme: shikiTheme,
        }),
      )
      .then((html) => {
        if (!cancelled) {
          setHighlightedHtml(html);
        }
      })
      .catch(() => {
        if (!cancelled) {
          setHighlightedHtml(null);
        }
      });

    return () => {
      cancelled = true;
    };
  }, [rawJson, theme]);

  if (!entry) return null;

  const isBookmarked = bookmarks.has(entry.id);
  const fieldEntries = Object.entries(entry.fields);

  const metaItems: ReadonlyArray<{ label: string; value: string }> = [
    { label: "Entry ID", value: `#${entry.id}` },
    { label: "Timestamp", value: entry.timestamp },
    { label: "Level", value: entry.level },
    { label: "Category", value: entry.category },
    { label: "Service", value: entry.service },
    { label: "Node", value: entry.node },
    { label: "Target", value: entry.target || "—" },
    { label: "Request ID", value: entry.request_id ?? "—" },
    { label: "Span", value: entry.span ?? "—" },
    { label: "Duration", value: entry.duration_ms !== null ? `${entry.duration_ms} ms` : "—" },
    { label: "Decision", value: entry.decision ?? "—" },
    { label: "Outcome", value: entry.outcome ?? "—" },
    { label: "File : Line", value: `${entry.file_path}:${entry.line_number}` },
  ];

  const handleCopyJson = async () => {
    try {
      await navigator.clipboard.writeText(rawJson);
      toast.success(t.toasts.copied);
    } catch {
      toast.error(`${t.toasts.errorPrefix}: ${t.logs.clipboardUnavailable}`);
    }
  };

  return (
    <div
      className="fixed inset-0 z-50 flex justify-end"
      role="dialog"
      aria-modal="true"
      aria-label={t.logs.inspectEntry}
    >
      <button
        type="button"
        aria-label={t.common.close}
        onClick={() => setInspectedEntry(null)}
        className="fixed inset-0 bg-black/50 backdrop-blur-xs"
      />

      <PerimeterFrame
        as="aside"
        className="glass-strong drawer-slide z-10 flex h-full w-full max-w-2xl flex-col border-l border-[var(--border-default)] shadow-2xl"
      >
        {/* Header */}
        <div className="flex items-center justify-between gap-2 border-b border-[var(--border-subtle)] px-4 py-3">
          <div className="min-w-0">
            <div className="flex items-center gap-2">
              <span className="rounded bg-[var(--accent-soft)] px-1.5 py-0.5 font-mono text-[10.5px] font-bold text-[var(--accent)]">
                {entry.level}
              </span>
              <span className="truncate font-mono text-[13px] font-semibold text-[var(--fg-primary)]">
                {entry.service}
              </span>
              {entry.simulated && (
                <span className="rounded bg-[var(--status-info-bg)] px-1.5 py-0.5 font-mono text-[9.5px] font-bold text-[var(--status-info)]">
                  SIM
                </span>
              )}
            </div>
            <p className="mt-0.5 truncate text-[12px] text-[var(--fg-secondary)]">
              {entry.message}
            </p>
          </div>

          <button
            ref={closeButtonRef}
            type="button"
            onClick={() => setInspectedEntry(null)}
            className={`${FOCUS_RING} grid h-8 w-8 shrink-0 place-items-center rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--fg-secondary)] hover:text-[var(--fg-primary)]`}
            aria-label={t.common.close}
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        {/* Quick Actions */}
        <div className="flex flex-wrap items-center gap-1.5 border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] px-4 py-2">
          <button
            type="button"
            onClick={() => void handleCopyJson()}
            className={`${FOCUS_RING} inline-flex h-7 items-center gap-1.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-card)] px-2.5 text-[11px] font-medium text-[var(--fg-primary)] hover:border-[var(--accent-border)]`}
          >
            <Copy className="h-3 w-3 text-[var(--accent)]" />
            <span>{t.logs.copyJson}</span>
          </button>

          {entry.request_id && (
            <>
              <button
                type="button"
                onClick={() => {
                  if (entry.request_id) {
                    openTraceInTraces(entry.request_id);
                    setInspectedEntry(null);
                  }
                }}
                className={`${FOCUS_RING} inline-flex h-7 items-center gap-1.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-card)] px-2.5 text-[11px] font-medium text-[var(--fg-primary)] hover:border-[var(--accent-border)]`}
              >
                <GitBranch className="h-3 w-3 text-[var(--accent)]" />
                <span>{t.logs.inspectTrace}</span>
              </button>

              <button
                type="button"
                onClick={() => {
                  if (entry.request_id) {
                    updateTabFilter(activeTabId, { requestId: entry.request_id });
                    setInspectedEntry(null);
                  }
                }}
                className={`${FOCUS_RING} inline-flex h-7 items-center gap-1.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-card)] px-2.5 text-[11px] font-medium text-[var(--fg-secondary)] hover:border-[var(--accent-border)] hover:text-[var(--fg-primary)]`}
              >
                <Filter className="h-3 w-3" />
                <span>{t.logs.filterTrace}</span>
              </button>
            </>
          )}

          <button
            type="button"
            onClick={() => {
              openServiceInLogs(entry.service);
              setInspectedEntry(null);
            }}
            className={`${FOCUS_RING} inline-flex h-7 items-center gap-1.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-card)] px-2.5 text-[11px] font-medium text-[var(--fg-secondary)] hover:border-[var(--accent-border)] hover:text-[var(--fg-primary)]`}
          >
            <Server className="h-3 w-3" />
            <span>{t.logs.filterService}</span>
          </button>

          {entry.file_path && (
            <button
              type="button"
              onClick={() => {
                openFileInLogs(entry.file_path);
                setInspectedEntry(null);
              }}
              className={`${FOCUS_RING} inline-flex h-7 items-center gap-1.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-card)] px-2.5 text-[11px] font-medium text-[var(--fg-secondary)] hover:border-[var(--accent-border)] hover:text-[var(--fg-primary)]`}
            >
              <FileCode2 className="h-3 w-3" />
              <span>{t.logs.filterFile}</span>
            </button>
          )}

          <button
            type="button"
            onClick={() => toggleBookmark(entry.id)}
            className={cn(
              FOCUS_RING,
              "ml-auto inline-flex h-7 items-center gap-1.5 rounded-lg border px-2.5 text-[11px] font-medium",
              isBookmarked
                ? "border-[var(--status-warning-border)] bg-[var(--status-warning-bg)] text-[var(--status-warning)]"
                : "border-[var(--border-subtle)] bg-[var(--bg-card)] text-[var(--fg-secondary)] hover:text-[var(--fg-primary)]",
            )}
          >
            <Star className={cn("h-3 w-3", isBookmarked && "fill-current")} />
            <span>{isBookmarked ? t.logs.bookmarked : t.logs.bookmark}</span>
          </button>
        </div>

        {/* Scrollable Body */}
        <ScrollArea className="flex-1" viewportClassName="flex flex-col gap-4 p-4">
          {/* 13-Field Metadata Grid */}
          <section>
            <h3 className="mb-2 font-mono text-[10.5px] font-semibold uppercase tracking-wider text-[var(--fg-muted)]">
              {t.logs.metadata} ({metaItems.length})
            </h3>
            <div className="grid grid-cols-1 gap-1.5 sm:grid-cols-2">
              {metaItems.map((item) => (
                <div
                  key={item.label}
                  className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5"
                >
                  <div className="font-mono text-[9.5px] uppercase text-[var(--fg-muted)]">
                    {item.label}
                  </div>
                  <div className="mt-0.5 break-all font-mono text-[11.5px] text-[var(--fg-primary)]">
                    {item.value}
                  </div>
                </div>
              ))}
            </div>
          </section>

          {/* Structured Fields */}
          {fieldEntries.length > 0 && (
            <section>
              <h3 className="mb-2 font-mono text-[10.5px] font-semibold uppercase tracking-wider text-[var(--fg-muted)]">
                {t.logs.structuredFields} ({fieldEntries.length})
              </h3>
              <div className="flex flex-wrap gap-1.5">
                {fieldEntries.map(([k, v]) => (
                  <span
                    key={k}
                    className="inline-flex items-center gap-1 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 py-1 font-mono text-[11px]"
                  >
                    <span className="text-[var(--fg-muted)]">{k}=</span>
                    <span className="text-[var(--fg-primary)]">{v}</span>
                  </span>
                ))}
              </div>
            </section>
          )}

          {/* Shiki Syntax-Highlighted JSON Payload */}
          <section>
            <h3 className="mb-2 font-mono text-[10.5px] font-semibold uppercase tracking-wider text-[var(--fg-muted)]">
              {t.logs.rawJson}
            </h3>
            {highlightedHtml ? (
              <div
                className="overflow-x-auto rounded-xl border border-[var(--border-subtle)] text-[12px] leading-relaxed [&>pre]:m-0 [&>pre]:p-3.5 [&>pre]:font-mono"
                // biome-ignore lint/security/noDangerouslySetInnerHtml: Shiki generates static syntax-highlighted HTML from JSON.stringify
                dangerouslySetInnerHTML={{ __html: highlightedHtml }}
              />
            ) : (
              <pre className="overflow-x-auto rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3.5 font-mono text-[12px] leading-relaxed text-[var(--fg-primary)]">
                {rawJson}
              </pre>
            )}
          </section>
        </ScrollArea>
      </PerimeterFrame>
    </div>
  );
}
