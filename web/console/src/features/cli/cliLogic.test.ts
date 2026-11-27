import { describe, expect, it } from "vitest";
import { parseCliSchema } from "@/api/cliSchema";
import realSchema from "@/test/fixtures/cli-schema.json";
import {
  abortRunningBlocks,
  applyServerMessage,
  type CommandBlock,
  parseServerMessage,
  visibleBlockError,
} from "./cliBlocks";
import {
  buildAutocompleteSuggestions,
  buildCommandTemplate,
  fillTemplate,
  filterCommands,
  firstPlaceholderRange,
  groupCommands,
  scrubSensitiveCommand,
} from "./cliHelpers";

const commands = parseCliSchema(realSchema).commands;

function command(actionId: string) {
  const found = commands.find((cmd) => cmd.actionId === actionId);
  if (!found) throw new Error(`fixture lacks ${actionId}`);
  return found;
}

function running(execId: string): CommandBlock {
  return {
    execId,
    command: "users find x",
    dryRun: false,
    startedAt: "2026-11-26T21:00:00.000Z",
    chunks: [],
    prompt: null,
    status: "running",
    exitCode: null,
    durationMs: null,
    error: null,
  };
}

describe("cli helpers", () => {
  it("groups commands in the operator order", () => {
    expect(groupCommands(commands).map(([group]) => group)).toEqual([
      "terminals",
      "users",
      "payments",
      "audit",
      "system",
    ]);
  });

  it("filters by path, description and action id", () => {
    expect(filterCommands(commands, "erase").map((cmd) => cmd.actionId)).toEqual(["users.erase"]);
    expect(filterCommands(commands, "  ")).toHaveLength(commands.length);
  });

  it("builds templates with value placeholders and selects the first one", () => {
    const template = buildCommandTemplate(command("users.erase"));
    expect(template).toBe('users erase <USER_ID> --reason ""');
    expect(firstPlaceholderRange(template)).toEqual([12, 21]);
    expect(firstPlaceholderRange('payments stuck --reason ""')).toEqual([25, 25]);
    expect(firstPlaceholderRange("terminals list")).toBeNull();
  });

  it("completes command paths, then flags without web-blocked ones", () => {
    expect(buildAutocompleteSuggestions("users e", commands)[0]?.insert).toBe("users erase ");

    const flags = buildAutocompleteSuggestions("users erase 1234 ", commands).map((s) => s.label);
    expect(flags.some((label) => label.startsWith("--reason"))).toBe(true);
    expect(flags).not.toContain("--yes");
  });

  it("completes positional and option values from possibleValues", () => {
    const levels = buildAutocompleteSuggestions("log-level set ", commands);
    expect(levels.slice(0, 3).map((s) => s.label)).toEqual(["off", "important", "all"]);
    expect(buildAutocompleteSuggestions("log-level set im", commands)[0]?.insert).toBe(
      "log-level set important ",
    );
    expect(buildAutocompleteSuggestions("terminals list --tenant ", commands)).toEqual([]);
  });

  it("scrubs secrets from history and fills templates", () => {
    expect(scrubSensitiveCommand("x --token abc --key=zzz")).toBe(
      "x --token [REDACTED] --key=[REDACTED]",
    );
    expect(fillTemplate("in {seconds}s, {missing}", { seconds: 5 })).toBe("in 5s, {missing}");
  });
});

describe("cli blocks", () => {
  const nextId = (() => {
    let id = 0;
    return () => ++id;
  })();

  it("routes replies by execId and ignores unknown or finished blocks", () => {
    let blocks = [running("a"), running("b")];
    blocks = applyServerMessage(
      blocks,
      { type: "chunk", execId: "a", stream: "stdout", data: "ok\n" },
      nextId,
    );
    blocks = applyServerMessage(
      blocks,
      { type: "exit", execId: "a", code: 0, durationMs: 12, error: null },
      nextId,
    );
    blocks = applyServerMessage(
      blocks,
      { type: "chunk", execId: "a", stream: "stdout", data: "late" },
      nextId,
    );
    blocks = applyServerMessage(
      blocks,
      { type: "exit", execId: "zzz", code: 0, durationMs: 1, error: null },
      nextId,
    );

    expect(blocks[0]).toMatchObject({ status: "done", exitCode: 0, durationMs: 12 });
    expect(blocks[0]?.chunks.map((c) => c.data)).toEqual(["ok\n"]);
    expect(blocks[1]?.status).toBe("running");
  });

  it("marks a non-zero exit as an error and never shows the same error twice", () => {
    let [block] = applyServerMessage(
      [running("a")],
      { type: "chunk", execId: "a", stream: "stderr", data: "error: boom\n" },
      nextId,
    );
    [block] = applyServerMessage(
      block ? [block] : [],
      { type: "exit", execId: "a", code: 1, durationMs: 3, error: "boom" },
      nextId,
    );
    expect(block?.status).toBe("error");
    expect(block && visibleBlockError(block)).toBeNull();
    expect(visibleBlockError({ ...running("c"), error: "silent failure" })).toBe("silent failure");
  });

  it("aborts running blocks on disconnect without touching finished ones", () => {
    const done: CommandBlock = { ...running("d"), status: "done", exitCode: 0 };
    const result = abortRunningBlocks([running("r"), done], "lost");
    expect(result[0]).toMatchObject({ status: "aborted", error: "lost" });
    expect(result[1]).toBe(done);
  });

  it("parses only well-formed server messages", () => {
    expect(parseServerMessage('{"type":"started","execId":"a"}')).toEqual({
      type: "started",
      execId: "a",
    });
    expect(parseServerMessage("not json")).toBeNull();
    expect(parseServerMessage('{"type":"exit"}')).toBeNull();
    expect(parseServerMessage(new ArrayBuffer(2))).toBeNull();
  });
});
