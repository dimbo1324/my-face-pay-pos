import type { CliWsServerMsg } from "@/api/types";

export type ActiveSafetyPrompt = Extract<CliWsServerMsg, { type: "prompt" }>;

export interface OutputChunk {
  id: number;
  stream: "stdout" | "stderr";
  data: string;
}

export type CommandBlockStatus = "running" | "done" | "error" | "aborted";

export interface CommandBlock {
  execId: string;
  command: string;
  dryRun: boolean;
  startedAt: string;
  chunks: OutputChunk[];
  prompt: ActiveSafetyPrompt | null;
  status: CommandBlockStatus;
  exitCode: number | null;
  durationMs: number | null;
  error: string | null;
}

export function parseServerMessage(raw: unknown): CliWsServerMsg | null {
  if (typeof raw !== "string") return null;
  try {
    const parsed = JSON.parse(raw) as unknown;
    if (typeof parsed !== "object" || parsed === null) return null;
    const record = parsed as Record<string, unknown>;
    if (typeof record.type !== "string" || typeof record.execId !== "string") return null;
    return parsed as CliWsServerMsg;
  } catch {
    return null;
  }
}

/**
 * Folds one server message into the block it belongs to. Messages for unknown execution ids, and
 * anything arriving after a block finished, are ignored: a late reply never revives a command.
 */
export function applyServerMessage(
  blocks: readonly CommandBlock[],
  msg: CliWsServerMsg,
  nextChunkId: () => number,
): CommandBlock[] {
  return blocks.map((block) => {
    if (block.execId !== msg.execId || block.status !== "running") return block;
    switch (msg.type) {
      case "started":
        return block;
      case "chunk":
        return {
          ...block,
          chunks: [...block.chunks, { id: nextChunkId(), stream: msg.stream, data: msg.data }],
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
  });
}

export function abortRunningBlocks(
  blocks: readonly CommandBlock[],
  reason: string,
): CommandBlock[] {
  return blocks.map((block) =>
    block.status === "running"
      ? { ...block, prompt: null, status: "aborted", error: reason }
      : block,
  );
}

/** The exit error is shown only when the command did not already print it on stderr. */
export function visibleBlockError(block: CommandBlock): string | null {
  if (!block.error) return null;
  const printed = block.chunks.some(
    (chunk) => chunk.stream === "stderr" && chunk.data.includes(block.error ?? ""),
  );
  return printed ? null : block.error;
}

export function blockToClipboardText(block: CommandBlock): string {
  const error = visibleBlockError(block);
  return [
    `$ facepay-admin ${block.command}`,
    ...block.chunks.map((chunk) => chunk.data.replace(/\n$/, "")),
    error ? `ERROR: ${error}` : "",
  ]
    .filter(Boolean)
    .join("\n");
}
