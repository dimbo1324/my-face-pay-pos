import {
  Copy,
  CornerDownLeft,
  PanelBottom,
  PanelLeft,
  Pause,
  Play,
  Radio,
  Shield,
  Terminal,
  Trash2,
  X,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { toast } from "sonner";
import { createCliWebSocketUrl } from "@/api/client";
import type { CliCommandSchema, CliWsClientMsg, CliWsServerMsg } from "@/api/types";
import { useI18n } from "@/i18n/useI18n";
import { cn } from "@/shared/lib/cn";
import { useConsoleStore } from "@/store/useConsoleStore";
import { CliSchemaRail } from "./CliSchemaRail";
import {
  appendCommandHistory,
  buildAutocompleteSuggestions,
  loadCommandHistory,
  WS_BACKOFF_MS,
} from "./cliHelpers";
import { type ActiveSafetyPrompt, SafetyPromptCard } from "./SafetyPromptCard";

type WsStatus = "connected" | "reconnecting" | "offline";

interface OutputChunk {
  id: number;
  stream: "stdout" | "stderr";
  data: string;
}

interface CommandBlock {
  execId: string;
  command: string;
  dryRun: boolean;
  startedAt: string;
  chunks: OutputChunk[];
  prompt: ActiveSafetyPrompt | null;
  status: "running" | "done" | "error" | "aborted";
  exitCode: number | null;
  durationMs: number | null;
  error: string | null;
}

const GROUP_ORDER = ["terminals", "users", "payments", "audit", "system", "logs"];

export function DomainCliWorkspace() {
  const { t } = useI18n();
  const capabilities = useConsoleStore((s) => s.capabilities);
  const cliSchema = useConsoleStore((s) => s.cliSchema);
  const blocksMode = useConsoleStore((s) => s.blocksMode);
  const entries = useConsoleStore((s) => s.entries);
  const pendingCliCommand = useConsoleStore((s) => s.pendingCliCommand);
  const consumePendingCliCommand = useConsoleStore((s) => s.consumePendingCliCommand);

  const [wsStatus, setWsStatus] = useState<WsStatus>("offline");
  const [railOpen, setRailOpen] = useState(true);
  const [tailOpen, setTailOpen] = useState(false);
  const [tailPaused, setTailPaused] = useState(false);
  const [tailClearedBeforeId, setTailClearedBeforeId] = useState(0);

  const [blocks, setBlocks] = useState<CommandBlock[]>([]);
  const [input, setInput] = useState("");
  const [dryRun, setDryRun] = useState(false);
  const [history, setHistory] = useState<string[]>(() => loadCommandHistory());
  const [historyCursor, setHistoryCursor] = useState<number>(-1);
  const [acOpen, setAcOpen] = useState(false);
  const [acIdx, setAcIdx] = useState(0);

  const wsRef = useRef<WebSocket | null>(null);
  const reconnectTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const attemptRef = useRef(0);
  const execSeqRef = useRef(1);
  const chunkSeqRef = useRef(1);
  const outputEndRef = useRef<HTMLDivElement | null>(null);
  const inputRef = useRef<HTMLInputElement | null>(null);

  const wsPath = capabilities?.cli.wsPath || "/ws/v1/cli";

  const sendWs = useCallback((msg: CliWsClientMsg): boolean => {
    const ws = wsRef.current;
    if (!ws || ws.readyState !== WebSocket.OPEN) {
      return false;
    }
    ws.send(JSON.stringify(msg));
    return true;
  }, []);

  // Connect to /ws/v1/cli with exponential backoff (1 -> 2 -> 5 -> 15s), NEVER auto-retrying mutations
  useEffect(() => {
    let disposed = false;

    const connect = () => {
      if (disposed || typeof WebSocket === "undefined") return;
      const url = createCliWebSocketUrl(wsPath);
      const ws = new WebSocket(url);
      wsRef.current = ws;

      ws.onopen = () => {
        if (disposed) return;
        attemptRef.current = 0;
        setWsStatus("connected");
      };

      ws.onmessage = (event) => {
        if (disposed) return;
        let msg: CliWsServerMsg;
        try {
          msg = JSON.parse(String(event.data)) as CliWsServerMsg;
        } catch {
          return;
        }

        setBlocks((prev) =>
          prev.map((block) => {
            if (block.execId !== msg.execId) return block;
            switch (msg.type) {
              case "started":
                return { ...block, status: "running" };
              case "chunk":
                return {
                  ...block,
                  chunks: [
                    ...block.chunks,
                    { id: chunkSeqRef.current++, stream: msg.stream, data: msg.data },
                  ],
                };
              case "prompt":
                return { ...block, prompt: msg };
              case "exit":
                return {
                  ...block,
                  prompt: null,
                  status: msg.code === 0 ? "done" : "error",
                  exitCode: msg.code,
                  durationMs: msg.durationMs,
                  error: msg.error,
                };
              default:
                return block;
            }
          }),
        );
      };

      ws.onclose = () => {
        if (disposed) return;
        wsRef.current = null;
        // Mark any in-flight command blocks as aborted (never auto-retry mutations!)
        setBlocks((prev) =>
          prev.map((b) =>
            b.status === "running"
              ? {
                  ...b,
                  prompt: null,
                  status: "aborted",
                  error: "WebSocket disconnected — command aborted (not auto-retried).",
                }
              : b,
          ),
        );

        const delay =
          WS_BACKOFF_MS[Math.min(attemptRef.current, WS_BACKOFF_MS.length - 1)] ?? 15000;
        attemptRef.current += 1;
        setWsStatus("reconnecting");
        reconnectTimerRef.current = setTimeout(() => {
          reconnectTimerRef.current = null;
          connect();
        }, delay);
      };

      ws.onerror = () => {
        setWsStatus("offline");
      };
    };

    connect();

    return () => {
      disposed = true;
      if (reconnectTimerRef.current) {
        clearTimeout(reconnectTimerRef.current);
        reconnectTimerRef.current = null;
      }
      if (wsRef.current) {
        wsRef.current.close();
        wsRef.current = null;
      }
    };
  }, [wsPath]);

  // Consume pendingCliCommand from Fleet / CommandPalette
  useEffect(() => {
    if (!pendingCliCommand) return;
    const cmd = consumePendingCliCommand();
    if (cmd) {
      setInput(cmd);
      inputRef.current?.focus();
    }
  }, [consumePendingCliCommand, pendingCliCommand]);

  // Scroll to bottom when blocks change
  const lastBlockChunks = blocks[blocks.length - 1]?.chunks.length ?? 0;
  useEffect(() => {
    if (blocks.length > 0 || lastBlockChunks >= 0) {
      outputEndRef.current?.scrollIntoView({ behavior: "smooth", block: "end" });
    }
  }, [blocks.length, lastBlockChunks]);

  const groupedCommands = useMemo(() => {
    const cmds = cliSchema?.commands ?? [];
    const map = new Map<string, CliCommandSchema[]>();
    for (const cmd of cmds) {
      const group = cmd.group || cmd.path[0] || "system";
      const list = map.get(group) ?? [];
      list.push(cmd);
      map.set(group, list);
    }
    return Array.from(map.entries()).sort(([a], [b]) => {
      const ia = GROUP_ORDER.indexOf(a);
      const ib = GROUP_ORDER.indexOf(b);
      if (ia !== -1 && ib !== -1) return ia - ib;
      if (ia !== -1) return -1;
      if (ib !== -1) return 1;
      return a.localeCompare(b);
    });
  }, [cliSchema?.commands]);

  const suggestions = useMemo(
    () => buildAutocompleteSuggestions(input, cliSchema?.commands ?? []),
    [cliSchema?.commands, input],
  );

  const runningBlock = useMemo(
    () => [...blocks].reverse().find((b) => b.status === "running") ?? null,
    [blocks],
  );

  const executeLine = (rawLine: string) => {
    const trimmed = rawLine.trim();
    if (!trimmed) return;
    const execId = `exec-${Date.now()}-${execSeqRef.current++}`;

    const nextBlock: CommandBlock = {
      execId,
      command: trimmed,
      dryRun,
      startedAt: new Date().toISOString().slice(11, 19),
      chunks: [],
      prompt: null,
      status: "running",
      exitCode: null,
      durationMs: null,
      error: null,
    };

    const sent = sendWs({ type: "exec", execId, line: trimmed, dryRun: dryRun || undefined });
    if (!sent) {
      nextBlock.status = "error";
      nextBlock.exitCode = 1;
      nextBlock.error = "Domain CLI WebSocket is not connected.";
    }

    setBlocks((prev) => [...prev, nextBlock]);
    setHistory((prev) => appendCommandHistory(prev, trimmed));
    setHistoryCursor(-1);
    setInput("");
    setAcOpen(false);
  };

  const cancelRunning = useCallback(() => {
    if (!runningBlock) return;
    sendWs({ type: "cancel", execId: runningBlock.execId });
  }, [runningBlock, sendWs]);

  const handleConfirmPrompt = useCallback(
    (block: CommandBlock, answer: string) => {
      if (!block.prompt) return;
      sendWs({
        type: "confirm",
        execId: block.execId,
        token: block.prompt.token,
        answer,
      });
      setBlocks((prev) =>
        prev.map((b) => (b.execId === block.execId ? { ...b, prompt: null } : b)),
      );
    },
    [sendWs],
  );

  const handleCancelPrompt = useCallback(
    (block: CommandBlock) => {
      sendWs({ type: "cancel", execId: block.execId });
      setBlocks((prev) =>
        prev.map((b) =>
          b.execId === block.execId
            ? { ...b, prompt: null, status: "aborted", error: "Cancelled by operator / timeout." }
            : b,
        ),
      );
    },
    [sendWs],
  );

  const tailEntries = useMemo(() => {
    if (tailPaused) return [];
    return entries.filter((e) => e.id > tailClearedBeforeId).slice(-60);
  }, [entries, tailClearedBeforeId, tailPaused]);

  const copyBlock = async (block: CommandBlock) => {
    const text = [
      `$ facepay-admin ${block.command}`,
      ...block.chunks.map((c) => c.data),
      block.error ? `ERROR: ${block.error}` : "",
    ]
      .filter(Boolean)
      .join("\n");
    try {
      await navigator.clipboard.writeText(text);
      toast.success(t.toasts.copied);
    } catch {
      toast.error(`${t.toasts.errorPrefix}: Clipboard unavailable`);
    }
  };

  return (
    <div className="flex h-full min-h-0 flex-col gap-2 p-3.5">
      {/* Header Bar */}
      <div className="glass-panel flex flex-wrap items-center justify-between gap-2 rounded-xl px-3 py-2">
        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => setRailOpen((v) => !v)}
            className={cn(
              "inline-flex h-7 items-center gap-1.5 rounded-lg border px-2 text-[11px] font-medium",
              railOpen
                ? "border-[var(--accent-border)] bg-[var(--accent-soft)] text-[var(--accent)]"
                : "border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--fg-secondary)]",
            )}
            title="Toggle schema rail"
          >
            <PanelLeft className="h-3.5 w-3.5" />
            <span>Schema</span>
          </button>

          <div className="flex items-center gap-1.5">
            <Terminal className="h-4 w-4 text-[var(--accent)]" />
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
            className="inline-flex items-center gap-1.5 rounded-full px-2 py-0.5 font-mono text-[10px] font-semibold"
            style={{
              background:
                wsStatus === "connected"
                  ? "var(--status-success-bg)"
                  : wsStatus === "reconnecting"
                    ? "var(--status-warning-bg)"
                    : "var(--status-danger-bg)",
              color:
                wsStatus === "connected"
                  ? "var(--status-success)"
                  : wsStatus === "reconnecting"
                    ? "var(--status-warning)"
                    : "var(--status-danger)",
            }}
          >
            <span
              className={cn("h-1.5 w-1.5 rounded-full", wsStatus === "connected" && "pulse-dot")}
              style={{ backgroundColor: "currentColor" }}
            />
            WS: {wsStatus}
          </span>
        </div>

        <div className="flex items-center gap-1.5">
          <span className="hidden items-center gap-1 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 py-1 font-mono text-[10px] text-[var(--fg-muted)] sm:inline-flex">
            <Shield className="h-3 w-3 text-[var(--accent)]" />
            Domain CLI · No OS PTY
          </span>

          <button
            type="button"
            onClick={() => setTailOpen((v) => !v)}
            className={cn(
              "inline-flex h-7 items-center gap-1.5 rounded-lg border px-2 text-[11px] font-medium",
              tailOpen
                ? "border-[var(--accent-border)] bg-[var(--accent-soft)] text-[var(--accent)]"
                : "border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--fg-secondary)]",
            )}
          >
            <PanelBottom className="h-3.5 w-3.5" />
            <span>Logs Tail</span>
          </button>

          <button
            type="button"
            onClick={() => setBlocks([])}
            className="inline-flex h-7 items-center gap-1 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 text-[11px] text-[var(--fg-secondary)] hover:text-[var(--fg-primary)]"
            title="Clear output (Ctrl+L)"
          >
            <Trash2 className="h-3 w-3" />
            <span>{t.cli.clearOutput}</span>
          </button>
        </div>
      </div>

      {/* Main Split: Left Schema Rail + Center Output & Input */}
      <div className="flex min-h-0 flex-1 gap-2.5 overflow-hidden">
        {/* Left Collapsible cli/schema (clap) Rail */}
        {railOpen && (
          <CliSchemaRail
            groupedCommands={groupedCommands}
            totalCommands={cliSchema?.commands.length ?? 0}
            onSelectTemplate={(template) => {
              setInput(template);
              inputRef.current?.focus();
            }}
          />
        )}

        {/* Center Terminal Column */}
        <div className="flex min-h-0 min-w-0 flex-1 flex-col gap-2 overflow-hidden">
          {/* Block-Grouped Output */}
          <div
            className="scroll-box min-h-0 flex-1 overflow-y-auto rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-pane)] p-3 font-mono"
            style={{ fontSize: "var(--term-size)", fontFamily: "var(--font-term)" }}
          >
            {blocks.length === 0 ? (
              <div className="flex h-full flex-col items-center justify-center gap-2 text-center text-[var(--fg-muted)]">
                <Terminal className="h-8 w-8 text-[var(--accent)] opacity-70" />
                <p className="text-[12.5px] text-[var(--fg-secondary)]">
                  FacePay Domain CLI ready — click a command from the schema rail or type below.
                </p>
                <p className="text-[11px]">
                  All destructive mutations enforce interactive <code>safety.rs</code> confirmation.
                </p>
              </div>
            ) : (
              <div className="flex flex-col gap-3">
                {blocks.map((block) => (
                  <article
                    key={block.execId}
                    className={cn(
                      "overflow-hidden transition-colors",
                      blocksMode
                        ? "rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-card)] shadow-xs"
                        : "border-b border-[var(--border-subtle)] pb-2",
                    )}
                  >
                    {/* Block Header */}
                    <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-1.5 text-[11px]">
                      <div className="flex min-w-0 items-center gap-2">
                        <span className="font-bold text-[var(--accent)]">facepay-admin ❯</span>
                        <span className="truncate font-semibold text-[var(--fg-primary)]">
                          {block.command}
                        </span>
                      </div>

                      <div className="flex shrink-0 items-center gap-1.5 text-[10px]">
                        {block.dryRun && (
                          <span className="rounded bg-[var(--status-info-bg)] px-1.5 py-0.5 font-bold text-[var(--status-info)]">
                            DRY-RUN
                          </span>
                        )}
                        {block.exitCode !== null && (
                          <span
                            className="rounded px-1.5 py-0.5 font-bold"
                            style={{
                              background:
                                block.exitCode === 0
                                  ? "var(--status-success-bg)"
                                  : "var(--status-danger-bg)",
                              color:
                                block.exitCode === 0
                                  ? "var(--status-success)"
                                  : "var(--status-danger)",
                            }}
                          >
                            exit {block.exitCode}
                          </span>
                        )}
                        {block.status === "running" && (
                          <span className="rounded bg-[var(--accent-soft)] px-1.5 py-0.5 font-bold text-[var(--accent)]">
                            RUNNING
                          </span>
                        )}
                        {block.status === "aborted" && (
                          <span className="rounded bg-[var(--status-warning-bg)] px-1.5 py-0.5 font-bold text-[var(--status-warning)]">
                            ABORTED
                          </span>
                        )}
                        {block.durationMs !== null && (
                          <span className="text-[var(--fg-muted)]">{block.durationMs}ms</span>
                        )}
                        <span className="text-[var(--fg-muted)]">{block.startedAt}</span>
                        <button
                          type="button"
                          onClick={() => void copyBlock(block)}
                          className="rounded p-1 text-[var(--fg-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--fg-primary)]"
                          title="Copy output"
                        >
                          <Copy className="h-3 w-3" />
                        </button>
                      </div>
                    </div>

                    {/* Block Body */}
                    <div className="px-3 py-2">
                      {block.chunks.map((chunk) => (
                        <pre
                          key={chunk.id}
                          className={cn(
                            "m-0 whitespace-pre-wrap break-words leading-relaxed",
                            chunk.stream === "stderr"
                              ? "text-[var(--status-danger)]"
                              : "text-[var(--fg-primary)]",
                          )}
                        >
                          {chunk.data}
                        </pre>
                      ))}

                      {block.prompt && (
                        <SafetyPromptCard
                          prompt={block.prompt}
                          onConfirm={(ans) => handleConfirmPrompt(block, ans)}
                          onCancel={() => handleCancelPrompt(block)}
                        />
                      )}

                      {block.error && (
                        <div className="mt-1.5 rounded-lg border border-[var(--status-danger-border)] bg-[var(--status-danger-bg)] px-2.5 py-1.5 text-[11px] text-[var(--status-danger)]">
                          {block.error}
                        </div>
                      )}
                    </div>
                  </article>
                ))}
                <div ref={outputEndRef} />
              </div>
            )}
          </div>

          {/* Controlled Bottom Input Dock */}
          <div className="relative">
            {/* Floating Tab Autocomplete Popup */}
            {acOpen && suggestions.length > 0 && (
              <div className="glass-strong absolute right-0 bottom-full left-0 z-30 mb-1.5 max-h-56 overflow-y-auto rounded-xl border border-[var(--border-default)] p-1.5 shadow-2xl">
                {suggestions.map((sug, idx) => (
                  <button
                    key={sug.label}
                    type="button"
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

            <div className="glass-panel flex items-center gap-2 rounded-xl px-3 py-2">
              <span className="shrink-0 font-mono text-[12px] font-bold text-[var(--accent)]">
                facepay-admin ❯
              </span>

              <input
                ref={inputRef}
                type="text"
                value={input}
                onChange={(e) => {
                  setInput(e.target.value);
                  setHistoryCursor(-1);
                }}
                onKeyDown={(e) => {
                  if (e.key === "Tab") {
                    e.preventDefault();
                    if (!acOpen) {
                      setAcOpen(true);
                      setAcIdx(0);
                    } else if (suggestions[acIdx]) {
                      setInput(suggestions[acIdx].insert);
                      setAcOpen(false);
                    }
                  } else if (e.key === "Escape") {
                    setAcOpen(false);
                  } else if (e.ctrlKey && e.key.toLowerCase() === "l") {
                    e.preventDefault();
                    setBlocks([]);
                  } else if (e.ctrlKey && e.key.toLowerCase() === "c") {
                    e.preventDefault();
                    if (runningBlock) {
                      cancelRunning();
                    } else {
                      setInput("");
                    }
                  } else if (e.key === "ArrowUp") {
                    e.preventDefault();
                    if (acOpen && suggestions.length > 0) {
                      setAcIdx((i) => (i - 1 + suggestions.length) % suggestions.length);
                    } else if (history.length > 0) {
                      const nextIdx =
                        historyCursor < 0 ? history.length - 1 : Math.max(0, historyCursor - 1);
                      setHistoryCursor(nextIdx);
                      setInput(history[nextIdx] ?? "");
                    }
                  } else if (e.key === "ArrowDown") {
                    e.preventDefault();
                    if (acOpen && suggestions.length > 0) {
                      setAcIdx((i) => (i + 1) % suggestions.length);
                    } else if (historyCursor >= 0) {
                      const nextIdx = historyCursor + 1;
                      if (nextIdx >= history.length) {
                        setHistoryCursor(-1);
                        setInput("");
                      } else {
                        setHistoryCursor(nextIdx);
                        setInput(history[nextIdx] ?? "");
                      }
                    }
                  } else if (e.key === "Enter") {
                    e.preventDefault();
                    if (acOpen && suggestions[acIdx]) {
                      setInput(suggestions[acIdx].insert);
                      setAcOpen(false);
                    } else {
                      executeLine(input);
                    }
                  }
                }}
                placeholder={t.cli.inputPlaceholder}
                className="min-w-0 flex-1 bg-transparent font-mono text-[12.5px] text-[var(--fg-primary)] outline-none placeholder:text-[var(--fg-muted)]"
              />

              <button
                type="button"
                onClick={() => setDryRun((v) => !v)}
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
                className="inline-flex h-7 shrink-0 items-center gap-1 rounded-lg px-2.5 font-mono text-[11px] font-bold"
                style={{ background: "var(--accent)", color: "var(--accent-on)" }}
              >
                <span>{t.cli.runCommand}</span>
                <CornerDownLeft className="h-3 w-3" />
              </button>
            </div>
          </div>

          {/* Collapsible Bottom Parallel Logs Tail Drawer (190px) */}
          {tailOpen && (
            <div className="flex h-[190px] shrink-0 flex-col overflow-hidden rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-pane)]">
              <div className="flex items-center justify-between border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-1.5">
                <div className="flex items-center gap-1.5 font-mono text-[10.5px] font-semibold text-[var(--fg-primary)]">
                  <Radio className="h-3 w-3 text-[var(--accent)]" />
                  <span>Parallel Logs Tail</span>
                </div>
                <div className="flex items-center gap-1">
                  <button
                    type="button"
                    onClick={() => setTailPaused((v) => !v)}
                    className="rounded px-2 py-0.5 font-mono text-[10px] text-[var(--fg-secondary)] hover:bg-[var(--bg-hover)]"
                  >
                    {tailPaused ? <Play className="h-3 w-3" /> : <Pause className="h-3 w-3" />}
                  </button>
                  <button
                    type="button"
                    onClick={() => setTailClearedBeforeId(entries[entries.length - 1]?.id ?? 0)}
                    className="rounded px-2 py-0.5 font-mono text-[10px] text-[var(--fg-secondary)] hover:bg-[var(--bg-hover)]"
                  >
                    Clear
                  </button>
                  <button
                    type="button"
                    onClick={() => setTailOpen(false)}
                    className="rounded p-0.5 text-[var(--fg-muted)] hover:text-[var(--fg-primary)]"
                    aria-label="Close logs tail"
                  >
                    <X className="h-3.5 w-3.5" />
                  </button>
                </div>
              </div>
              <div className="scroll-box min-h-0 flex-1 overflow-y-auto p-2 font-mono text-[11px]">
                {tailEntries.map((entry) => (
                  <div key={entry.id} className="flex items-center gap-2 py-0.5">
                    <span className="shrink-0 text-[var(--fg-muted)]">
                      {entry.timestamp.slice(11, 23)}
                    </span>
                    <span className="shrink-0 font-bold text-[var(--accent)]">{entry.level}</span>
                    <span className="shrink-0 text-[var(--fg-secondary)]">{entry.service}</span>
                    <span className="truncate text-[var(--fg-primary)]">{entry.message}</span>
                  </div>
                ))}
              </div>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
