import { Copy } from "lucide-react";
import { useI18n } from "@/i18n/useI18n";
import { cn } from "@/shared/lib/cn";
import { type CommandBlock, visibleBlockError } from "./cliBlocks";
import { SafetyPromptCard } from "./SafetyPromptCard";

export interface CliCommandBlockViewProps {
  block: CommandBlock;
  boxed: boolean;
  onCopy: (block: CommandBlock) => void;
  onConfirmPrompt: (block: CommandBlock, answer: string) => void;
  onCancelPrompt: (block: CommandBlock) => void;
}

const STAGGER_MS = 28;
const STAGGER_CAP = 10;

function chunkLines(data: string): string[] {
  const lines = data.split("\n");
  if (lines.length > 1 && lines[lines.length - 1] === "") lines.pop();
  return lines;
}

function Pill({ bg, fg, children }: { bg: string; fg: string; children: React.ReactNode }) {
  return (
    <span className="rounded px-1.5 py-0.5 font-bold" style={{ background: bg, color: fg }}>
      {children}
    </span>
  );
}

export function CliCommandBlockView({
  block,
  boxed,
  onCopy,
  onConfirmPrompt,
  onCancelPrompt,
}: CliCommandBlockViewProps) {
  const { t } = useI18n();
  const error = visibleBlockError(block);

  return (
    <article
      aria-label={block.command}
      aria-busy={block.status === "running"}
      className={cn(
        "enter-rise overflow-hidden transition-colors",
        boxed
          ? "rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-card)] shadow-xs"
          : "border-b border-[var(--border-subtle)] pb-2",
      )}
    >
      <header className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-1.5 text-[11px]">
        <div className="flex min-w-0 items-center gap-2">
          <span aria-hidden className="font-bold text-[var(--accent)]">
            ❯
          </span>
          <span className="truncate font-semibold text-[var(--fg-primary)]">{block.command}</span>
        </div>

        <div className="flex shrink-0 items-center gap-1.5 text-[10px]">
          {block.dryRun && (
            <Pill bg="var(--status-info-bg)" fg="var(--status-info)">
              DRY-RUN
            </Pill>
          )}
          {block.status === "running" && (
            <Pill bg="var(--accent-soft)" fg="var(--accent)">
              RUNNING
            </Pill>
          )}
          {block.status === "aborted" && (
            <Pill bg="var(--status-warning-bg)" fg="var(--status-warning)">
              ABORTED
            </Pill>
          )}
          {block.exitCode !== null && (
            <Pill
              bg={block.exitCode === 0 ? "var(--status-success-bg)" : "var(--status-danger-bg)"}
              fg={block.exitCode === 0 ? "var(--status-success)" : "var(--status-danger)"}
            >
              exit {block.exitCode}
            </Pill>
          )}
          {block.durationMs !== null && (
            <span className="text-[var(--fg-muted)]">{block.durationMs} ms</span>
          )}
          <time className="text-[var(--fg-muted)]" dateTime={block.startedAt}>
            {block.startedAt.slice(11, 19)} UTC
          </time>
          <button
            type="button"
            onClick={() => onCopy(block)}
            className="rounded p-1 text-[var(--fg-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--fg-primary)]"
            title={t.cli.copyOutput}
            aria-label={t.cli.copyOutput}
          >
            <Copy aria-hidden className="h-3 w-3" />
          </button>
        </div>
      </header>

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
            {chunkLines(chunk.data).map((line, index) => (
              <span
                // biome-ignore lint/suspicious/noArrayIndexKey: a chunk's lines never reorder
                key={index}
                className="enter-rise block"
                style={
                  {
                    "--enter-delay": `${Math.min(index, STAGGER_CAP) * STAGGER_MS}ms`,
                  } as React.CSSProperties
                }
              >
                {line.length > 0 ? line : "\u00a0"}
              </span>
            ))}
          </pre>
        ))}

        {block.status === "running" && block.chunks.length === 0 && !block.prompt && (
          <span className="pulse-dot inline-block h-3 w-1.5 bg-[var(--accent)]" aria-hidden />
        )}

        {block.prompt && (
          <SafetyPromptCard
            key={block.prompt.token}
            prompt={block.prompt}
            onConfirm={(answer) => onConfirmPrompt(block, answer)}
            onCancel={() => onCancelPrompt(block)}
          />
        )}

        {error && (
          <div
            role={block.status === "aborted" ? "status" : "alert"}
            className="mt-1.5 rounded-lg border border-[var(--status-danger-border)] bg-[var(--status-danger-bg)] px-2.5 py-1.5 text-[11px] text-[var(--status-danger)]"
          >
            {error}
          </div>
        )}
      </div>
    </article>
  );
}
