import {
  AlertTriangle,
  CornerDownLeft,
  PanelBottom,
  PanelLeft,
  RefreshCw,
  Shield,
  Terminal,
  Trash2,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { toast } from "sonner";
import type { CliWsServerMsg } from "@/api/types";
import { ScrollArea } from "@/components/scroll/ScrollArea";
import { useI18n } from "@/i18n/useI18n";
import { cn } from "@/shared/lib/cn";
import { useConsoleStore } from "@/store/useConsoleStore";
import { CliCommandBlockView } from "./CliCommandBlockView";
import { CliLogsTail } from "./CliLogsTail";
import { CliSchemaRail } from "./CliSchemaRail";
import {
  abortRunningBlocks,
  applyServerMessage,
  blockToClipboardText,
  type CommandBlock,
} from "./cliBlocks";
import {
  appendCommandHistory,
  buildAutocompleteSuggestions,
  fillTemplate,
  firstPlaceholderRange,
  loadCommandHistory,
} from "./cliHelpers";
import { type CliSocketStatus, useCliSocket } from "./useCliSocket";

const WS_COLORS: Record<CliSocketStatus, { bg: string; fg: string }> = {
  connected: { bg: "var(--status-success-bg)", fg: "var(--status-success)" },
  connecting: { bg: "var(--status-info-bg)", fg: "var(--status-info)" },
  reconnecting: { bg: "var(--status-warning-bg)", fg: "var(--status-warning)" },
  offline: { bg: "var(--status-danger-bg)", fg: "var(--status-danger)" },
};

const TOOLBAR_BUTTON =
  "inline-flex h-7 items-center gap-1.5 rounded-lg border px-2 text-[11px] font-medium focus-visible:outline focus-visible:outline-1 focus-visible:outline-[var(--accent)]";

export function DomainCliWorkspace() {
  const { t } = useI18n();
  const capabilities = useConsoleStore((s) => s.capabilities);
  const cliSchema = useConsoleStore((s) => s.cliSchema);
  const cliSchemaError = useConsoleStore((s) => s.cliSchemaError);
  const blocksMode = useConsoleStore((s) => s.blocksMode);
  const entries = useConsoleStore((s) => s.entries);
  const pendingCliCommand = useConsoleStore((s) => s.pendingCliCommand);
  const consumePendingCliCommand = useConsoleStore((s) => s.consumePendingCliCommand);

  const [railOpen, setRailOpen] = useState(true);
  const [tailOpen, setTailOpen] = useState(false);
  const [blocks, setBlocks] = useState<CommandBlock[]>([]);
  const [input, setInput] = useState("");
  const [dryRun, setDryRun] = useState(false);
  const [history, setHistory] = useState<string[]>(() => loadCommandHistory());
  const [historyCursor, setHistoryCursor] = useState<number>(-1);
  const [acOpen, setAcOpen] = useState(false);
  const [acIdx, setAcIdx] = useState(0);

  const execSeqRef = useRef(1);
  const chunkSeqRef = useRef(1);
  const outputEndRef = useRef<HTMLDivElement | null>(null);
  const inputRef = useRef<HTMLInputElement | null>(null);
  const pendingSelectionRef = useRef<[number, number] | null>(null);

  const adminApiConfigured =
    capabilities?.cli.adminApiConfigured ?? cliSchema?.adminApiConfigured ?? false;

  const socket = useCliSocket(capabilities?.cli.wsPath || "/ws/v1/cli", capabilities !== null, {
    onMessage: (msg: CliWsServerMsg) =>
      setBlocks((prev) => applyServerMessage(prev, msg, () => chunkSeqRef.current++)),
    onDisconnect: () => setBlocks((prev) => abortRunningBlocks(prev, t.cli.disconnected)),
  });
  const { send } = socket;

  const focusInput = useCallback((text?: string) => {
    if (text !== undefined) {
      setInput(text);
      pendingSelectionRef.current = firstPlaceholderRange(text);
    }
    inputRef.current?.focus();
  }, []);

  useEffect(() => {
    const range = pendingSelectionRef.current;
    if (!range || !inputRef.current) return;
    pendingSelectionRef.current = null;
    inputRef.current.setSelectionRange(range[0], range[1]);
  });

  useEffect(() => {
    if (!pendingCliCommand) return;
    const cmd = consumePendingCliCommand();
    if (cmd) focusInput(cmd);
  }, [consumePendingCliCommand, focusInput, pendingCliCommand]);

  const lastChunkCount = blocks[blocks.length - 1]?.chunks.length ?? 0;
  const lastPrompt = blocks[blocks.length - 1]?.prompt?.token ?? null;
  useEffect(() => {
    if (blocks.length === 0 && lastChunkCount === 0 && lastPrompt === null) return;
    outputEndRef.current?.scrollIntoView?.({ behavior: "smooth", block: "end" });
  }, [blocks.length, lastChunkCount, lastPrompt]);

  const commands = cliSchema?.commands ?? null;
  const suggestions = useMemo(
    () => buildAutocompleteSuggestions(input, commands ?? []),
    [commands, input],
  );

  const runningBlock = useMemo(
    () => [...blocks].reverse().find((b) => b.status === "running") ?? null,
    [blocks],
  );

  const executeLine = (rawLine: string) => {
    const trimmed = rawLine.trim();
    if (!trimmed || runningBlock) return;
    const execId = `exec-${Date.now()}-${execSeqRef.current++}`;
    const sent = send({ type: "exec", execId, line: trimmed, dryRun: dryRun || undefined });

    const nextBlock: CommandBlock = {
      execId,
      command: trimmed,
      dryRun,
      startedAt: new Date().toISOString(),
      chunks: [],
      prompt: null,
      status: sent ? "running" : "error",
      exitCode: null,
      durationMs: null,
      error: sent ? null : t.cli.notConnected,
    };

    setBlocks((prev) => [...prev, nextBlock]);
    setHistory((prev) => appendCommandHistory(prev, trimmed));
    setHistoryCursor(-1);
    setInput("");
    setAcOpen(false);
  };

  const cancelRunning = useCallback(() => {
    if (runningBlock) send({ type: "cancel", execId: runningBlock.execId });
  }, [runningBlock, send]);

  const handleConfirmPrompt = useCallback(
    (block: CommandBlock, answer: string) => {
      if (!block.prompt) return;
      send({ type: "confirm", execId: block.execId, token: block.prompt.token, answer });
      setBlocks((prev) =>
        prev.map((b) => (b.execId === block.execId ? { ...b, prompt: null } : b)),
      );
      inputRef.current?.focus();
    },
    [send],
  );

  const handleCancelPrompt = useCallback(
    (block: CommandBlock) => {
      send({ type: "cancel", execId: block.execId });
      setBlocks((prev) =>
        prev.map((b) =>
          b.execId === block.execId
            ? { ...b, prompt: null, status: "aborted", error: t.cli.cancelled }
            : b,
        ),
      );
      inputRef.current?.focus();
    },
    [send, t.cli.cancelled],
  );

  const copyBlock = async (block: CommandBlock) => {
    try {
      await navigator.clipboard.writeText(blockToClipboardText(block));
      toast.success(t.toasts.copied);
    } catch {
      toast.error(`${t.toasts.errorPrefix}: clipboard unavailable`);
    }
  };

  const onInputKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    const suggestion = suggestions[acIdx];
    if (e.key === "Tab") {
      e.preventDefault();
      if (!acOpen) {
        setAcOpen(true);
        setAcIdx(0);
      } else if (suggestion) {
        setInput(suggestion.insert);
        setAcIdx(0);
      }
    } else if (e.key === "Escape") {
      setAcOpen(false);
    } else if (e.ctrlKey && e.key.toLowerCase() === "l") {
      e.preventDefault();
      setBlocks([]);
    } else if (e.ctrlKey && e.key.toLowerCase() === "c" && !window.getSelection()?.toString()) {
      e.preventDefault();
      if (runningBlock) cancelRunning();
      else setInput("");
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      if (acOpen && suggestions.length > 0) {
        setAcIdx((i) => (i - 1 + suggestions.length) % suggestions.length);
      } else if (history.length > 0) {
        const nextIdx = historyCursor < 0 ? history.length - 1 : Math.max(0, historyCursor - 1);
        setHistoryCursor(nextIdx);
        setInput(history[nextIdx] ?? "");
      }
    } else if (e.key === "ArrowDown") {
      e.preventDefault();
      if (acOpen && suggestions.length > 0) {
        setAcIdx((i) => (i + 1) % suggestions.length);
      } else if (historyCursor >= 0) {
        const nextIdx = historyCursor + 1;
        setHistoryCursor(nextIdx >= history.length ? -1 : nextIdx);
        setInput(nextIdx >= history.length ? "" : (history[nextIdx] ?? ""));
      }
    } else if (e.key === "Enter") {
      e.preventDefault();
      if (acOpen && suggestion) {
        setInput(suggestion.insert);
        setAcOpen(false);
      } else {
        executeLine(input);
      }
    }
  };

  const wsLabel =
    socket.status === "reconnecting" && socket.retryInSecs !== null
      ? fillTemplate(t.cli.wsReconnecting, { seconds: socket.retryInSecs })
      : {
          connected: t.cli.wsConnected,
          connecting: t.cli.wsConnecting,
          reconnecting: t.cli.wsConnecting,
          offline: t.cli.wsOffline,
        }[socket.status];
  const wsColor = WS_COLORS[socket.status];
  const showAutocomplete = acOpen && suggestions.length > 0;

  return (
    <div className="flex h-full min-h-0 flex-col gap-2 p-3.5">
      <div className="glass-panel flex flex-wrap items-center justify-between gap-2 rounded-xl px-3 py-2">
        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={() => setRailOpen((v) => !v)}
            aria-pressed={railOpen}
            aria-label={t.cli.toggleSchema}
            title={t.cli.toggleSchema}
            className={cn(
              TOOLBAR_BUTTON,
              railOpen
                ? "border-[var(--accent-border)] bg-[var(--accent-soft)] text-[var(--accent)]"
                : "border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--fg-secondary)]",
            )}
          >
            <PanelLeft aria-hidden className="h-3.5 w-3.5" />
            <span>{t.cli.schemaTitle}</span>
          </button>

          <div className="flex items-center gap-1.5">
            <Terminal aria-hidden className="h-4 w-4 text-[var(--accent)]" />
            <span className="font-mono text-[12px] font-bold text-[var(--fg-primary)]">
              {cliSchema?.binary ?? "facepay-admin"}
            </span>
            {cliSchema?.version && (
              <span className="font-mono text-[10px] text-[var(--fg-muted)]">
                v{cliSchema.version}
              </span>
            )}
          </div>

          <span
            role="status"
            className="inline-flex items-center gap-1.5 rounded-full px-2 py-0.5 font-mono text-[10px] font-semibold"
            style={{ background: wsColor.bg, color: wsColor.fg }}
          >
            <span
              aria-hidden
              className={cn(
                "h-1.5 w-1.5 rounded-full",
                socket.status === "connected" && "pulse-dot",
              )}
              style={{ backgroundColor: "currentColor" }}
            />
            WS: {wsLabel}
          </span>
          {socket.status === "reconnecting" && (
            <button
              type="button"
              onClick={socket.reconnectNow}
              className={cn(
                TOOLBAR_BUTTON,
                "border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--fg-secondary)]",
              )}
            >
              <RefreshCw aria-hidden className="h-3 w-3" />
              {t.cli.reconnectNow}
            </button>
          )}
        </div>

        <div className="flex items-center gap-1.5">
          <span className="hidden items-center gap-1 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 py-1 font-mono text-[10px] text-[var(--fg-muted)] sm:inline-flex">
            <Shield aria-hidden className="h-3 w-3 text-[var(--accent)]" />
            {t.cli.noOsPty}
          </span>

          <button
            type="button"
            onClick={() => setTailOpen((v) => !v)}
            aria-pressed={tailOpen}
            className={cn(
              TOOLBAR_BUTTON,
              tailOpen
                ? "border-[var(--accent-border)] bg-[var(--accent-soft)] text-[var(--accent)]"
                : "border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--fg-secondary)]",
            )}
          >
            <PanelBottom aria-hidden className="h-3.5 w-3.5" />
            <span>{t.cli.logsTail}</span>
          </button>

          <button
            type="button"
            onClick={() => {
              setBlocks([]);
              inputRef.current?.focus();
            }}
            disabled={blocks.length === 0}
            className={cn(
              TOOLBAR_BUTTON,
              "border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--fg-secondary)] hover:text-[var(--fg-primary)] disabled:opacity-40",
            )}
            title={`${t.cli.clearOutput} (Ctrl+L)`}
          >
            <Trash2 aria-hidden className="h-3 w-3" />
            <span>{t.cli.clearOutput}</span>
          </button>
        </div>
      </div>

      {capabilities && !adminApiConfigured && (
        <div
          role="note"
          className="flex items-start gap-2 rounded-xl border border-[var(--status-warning-border)] bg-[var(--status-warning-bg)] px-3 py-2 text-[11px] text-[var(--fg-primary)]"
        >
          <AlertTriangle
            aria-hidden
            className="mt-0.5 h-3.5 w-3.5 shrink-0 text-[var(--status-warning)]"
          />
          <p>
            <strong className="text-[var(--status-warning)]">
              {t.cli.adminNotConfiguredTitle}.
            </strong>{" "}
            {t.cli.adminNotConfiguredBody}
          </p>
        </div>
      )}

      <div className="flex min-h-0 flex-1 gap-2.5 overflow-hidden">
        {railOpen && (
          <CliSchemaRail
            commands={commands}
            error={cliSchemaError}
            adminApiConfigured={adminApiConfigured}
            onSelectTemplate={(template) => focusInput(template)}
          />
        )}

        <div className="flex min-h-0 min-w-0 flex-1 flex-col gap-2 overflow-hidden">
          <ScrollArea
            role="log"
            aria-label={t.cli.outputRegion}
            frame
            className="flex-1 overflow-hidden rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-pane)]"
            viewportClassName="p-3 font-mono"
            style={{ fontSize: "var(--term-size)", fontFamily: "var(--font-term)" }}
          >
            {blocks.length === 0 ? (
              <div className="flex h-full flex-col items-center justify-center gap-2 text-center text-[var(--fg-muted)]">
                <Terminal aria-hidden className="h-8 w-8 text-[var(--accent)] opacity-70" />
                <p className="text-[12.5px] font-semibold text-[var(--fg-secondary)]">
                  {t.cli.emptyTitle}
                </p>
                <p className="max-w-md text-[11px]">{t.cli.emptyHint}</p>
                <p className="text-[10.5px]">{t.cli.autocompleteHint}</p>
              </div>
            ) : (
              <div className="flex flex-col gap-3">
                {blocks.map((block) => (
                  <CliCommandBlockView
                    key={block.execId}
                    block={block}
                    boxed={blocksMode}
                    onCopy={(b) => void copyBlock(b)}
                    onConfirmPrompt={handleConfirmPrompt}
                    onCancelPrompt={handleCancelPrompt}
                  />
                ))}
                <div ref={outputEndRef} />
              </div>
            )}
          </ScrollArea>

          <div className="relative">
            {showAutocomplete && (
              <div
                id="cli-autocomplete"
                role="listbox"
                aria-label={t.cli.suggestions}
                className="glass-strong absolute right-0 bottom-full left-0 z-30 mb-1.5 max-h-56 overflow-y-auto rounded-xl border border-[var(--border-default)] p-1.5 shadow-2xl"
              >
                {suggestions.map((sug, idx) => (
                  <button
                    key={sug.label}
                    id={`cli-ac-${idx}`}
                    type="button"
                    role="option"
                    aria-selected={idx === acIdx}
                    tabIndex={-1}
                    onMouseDown={(e) => e.preventDefault()}
                    onClick={() => {
                      setInput(sug.insert);
                      setAcOpen(false);
                      inputRef.current?.focus();
                    }}
                    className={cn(
                      "flex w-full items-center justify-between gap-2 rounded-lg px-2.5 py-1.5 text-left font-mono text-[11.5px]",
                      idx === acIdx
                        ? "bg-[var(--accent-soft)] text-[var(--fg-primary)]"
                        : "text-[var(--fg-secondary)] hover:bg-[var(--bg-hover)]",
                    )}
                  >
                    <span className="font-semibold text-[var(--accent)]">{sug.label}</span>
                    <span className="truncate text-[10.5px] text-[var(--fg-muted)]">
                      {sug.detail}
                    </span>
                  </button>
                ))}
              </div>
            )}

            <div className="glass-panel flex items-center gap-2 rounded-xl px-3 py-2 focus-within:ring-1 focus-within:ring-[var(--accent-border)]">
              <span
                aria-hidden
                className="shrink-0 font-mono text-[12px] font-bold text-[var(--accent)]"
              >
                facepay-admin ❯
              </span>

              <input
                ref={inputRef}
                type="text"
                role="combobox"
                aria-label={t.cli.commandInput}
                aria-expanded={showAutocomplete}
                aria-controls="cli-autocomplete"
                aria-autocomplete="list"
                aria-activedescendant={showAutocomplete ? `cli-ac-${acIdx}` : undefined}
                autoComplete="off"
                spellCheck={false}
                value={input}
                onChange={(e) => {
                  setInput(e.target.value);
                  setHistoryCursor(-1);
                  setAcIdx(0);
                }}
                onKeyDown={onInputKeyDown}
                onBlur={() => setAcOpen(false)}
                placeholder={t.cli.inputPlaceholder}
                className="min-w-0 flex-1 bg-transparent font-mono text-[12.5px] text-[var(--fg-primary)] outline-none placeholder:text-[var(--fg-muted)]"
              />

              <button
                type="button"
                onClick={() => setDryRun((v) => !v)}
                aria-pressed={dryRun}
                className={cn(
                  "h-7 shrink-0 rounded-lg border px-2 font-mono text-[10.5px] font-semibold transition-colors",
                  dryRun
                    ? "border-[var(--status-info-border)] bg-[var(--status-info-bg)] text-[var(--status-info)]"
                    : "border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--fg-muted)] hover:text-[var(--fg-primary)]",
                )}
              >
                {t.cli.dryRunToggle}
              </button>

              <button
                type="button"
                onClick={() => executeLine(input)}
                disabled={
                  input.trim().length === 0 ||
                  socket.status !== "connected" ||
                  runningBlock !== null
                }
                className="inline-flex h-7 shrink-0 items-center gap-1 rounded-lg px-2.5 font-mono text-[11px] font-bold disabled:cursor-not-allowed disabled:opacity-45"
                style={{ background: "var(--accent)", color: "var(--accent-on)" }}
              >
                <span>{t.cli.runCommand}</span>
                <CornerDownLeft aria-hidden className="h-3 w-3" />
              </button>
            </div>
          </div>

          {tailOpen && <CliLogsTail entries={entries} onClose={() => setTailOpen(false)} />}
        </div>
      </div>
    </div>
  );
}
