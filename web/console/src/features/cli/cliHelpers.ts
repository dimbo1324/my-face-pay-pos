import { buildSafeStorage } from "@/api/client";
import type { CliCommandSchema, CliOptionSchema } from "@/api/types";

const HISTORY_STORAGE_KEY = "fp_cmd_history";
const MAX_HISTORY_ITEMS = 200;
const MAX_SUGGESTIONS = 10;
const storage = buildSafeStorage();

const SECRET_FLAG_REGEX =
  /(--?(?:key|password|passwd|token|secret|api[-_]?key|private[-_]?key)(?:=|\s+))(?:"[^"]*"|'[^']*'|\S+)/gi;
const AGE_KEY_REGEX = /AGE-SECRET-KEY-[A-Z0-9]+/g;
const PLACEHOLDER_REGEX = /<[^<>\s]+>|""/;

const GROUP_ORDER = ["terminals", "users", "payments", "audit", "system", "logs"];

export const WS_BACKOFF_MS: ReadonlyArray<number> = [1000, 2000, 5000, 15000];

export function scrubSensitiveCommand(line: string): string {
  return line
    .replace(AGE_KEY_REGEX, "AGE-SECRET-KEY-[REDACTED]")
    .replace(SECRET_FLAG_REGEX, "$1[REDACTED]");
}

export function fillTemplate(template: string, vars: Record<string, string | number>): string {
  return template.replace(/\{(\w+)\}/g, (match, key: string) =>
    key in vars ? String(vars[key]) : match,
  );
}

export function loadCommandHistory(): string[] {
  const raw = storage.getItem(HISTORY_STORAGE_KEY);
  if (!raw) return [];
  try {
    const parsed = JSON.parse(raw) as unknown;
    if (!Array.isArray(parsed)) return [];
    return parsed
      .filter((item): item is string => typeof item === "string" && item.trim().length > 0)
      .slice(-MAX_HISTORY_ITEMS);
  } catch {
    return [];
  }
}

export function appendCommandHistory(existing: readonly string[], rawLine: string): string[] {
  const trimmed = rawLine.trim();
  if (!trimmed) return [...existing];
  const scrubbed = scrubSensitiveCommand(trimmed);
  const filtered = existing.filter((entry) => entry !== scrubbed);
  const next = [...filtered, scrubbed].slice(-MAX_HISTORY_ITEMS);
  storage.setItem(HISTORY_STORAGE_KEY, JSON.stringify(next));
  return next;
}

export interface AutocompleteSuggestion {
  insert: string;
  label: string;
  detail: string;
  risk?: CliCommandSchema["risk"];
}

function flagOf(opt: CliOptionSchema): string {
  if (opt.long) return `--${opt.long}`;
  return opt.short ? `-${opt.short}` : "";
}

function isWebUsable(cmd: CliCommandSchema, opt: CliOptionSchema): boolean {
  const flag = flagOf(opt);
  return flag !== "" && !opt.webBlocked && !cmd.webBlockedFlags.includes(flag);
}

function matchCommand(
  normalized: string,
  commands: readonly CliCommandSchema[],
): CliCommandSchema | undefined {
  return [...commands]
    .sort((a, b) => b.path.length - a.path.length)
    .find((cmd) => {
      const prefix = cmd.path.join(" ").toLowerCase();
      return normalized.startsWith(`${prefix} `);
    });
}

function valueSuggestions(
  base: string,
  values: readonly string[],
  partial: string,
  detail: string,
): AutocompleteSuggestion[] {
  return values
    .filter((value) => value.toLowerCase().startsWith(partial.toLowerCase()))
    .map((value) => ({ insert: `${base}${value} `, label: value, detail }));
}

function argumentSuggestions(trimmed: string, cmd: CliCommandSchema): AutocompleteSuggestion[] {
  const tokens = trimmed.split(/\s+/).filter(Boolean);
  const endsWithSpace = /\s$/.test(trimmed);
  const partial = endsWithSpace ? "" : (tokens[tokens.length - 1] ?? "");
  const complete = endsWithSpace ? tokens : tokens.slice(0, -1);
  const base = complete.length > 0 ? `${complete.join(" ")} ` : "";
  const args = complete.slice(cmd.path.length);

  const previous = args[args.length - 1];
  const previousOption = cmd.options.find((opt) => flagOf(opt) === previous);
  if (previousOption?.takesValue) {
    return previousOption.possibleValues.length > 0
      ? valueSuggestions(base, previousOption.possibleValues, partial, previousOption.help)
      : [];
  }

  let positionalCount = 0;
  for (let index = 0; index < args.length; index += 1) {
    const token = args[index] ?? "";
    if (token.startsWith("-")) {
      const opt = cmd.options.find((candidate) => flagOf(candidate) === token);
      if (opt?.takesValue) index += 1;
    } else {
      positionalCount += 1;
    }
  }

  const nextPositional = cmd.positionals[positionalCount];
  const positional =
    nextPositional && !partial.startsWith("-") && nextPositional.possibleValues.length > 0
      ? valueSuggestions(base, nextPositional.possibleValues, partial, nextPositional.help)
      : [];

  const flags = cmd.options
    .filter((opt) => isWebUsable(cmd, opt))
    .filter((opt) => !complete.includes(flagOf(opt)) || opt.repeatable)
    .filter((opt) => flagOf(opt).toLowerCase().startsWith(partial.toLowerCase()))
    .map((opt) => {
      const flag = flagOf(opt);
      return {
        insert: `${base}${flag} `,
        label: opt.valueName ? `${flag} <${opt.valueName}>` : flag,
        detail: opt.help,
      };
    });

  return [...positional, ...flags].slice(0, MAX_SUGGESTIONS);
}

export function buildAutocompleteSuggestions(
  input: string,
  commands: readonly CliCommandSchema[],
): AutocompleteSuggestion[] {
  const trimmed = input.trimStart();
  const normalized = trimmed.toLowerCase();

  const matchedCmd = matchCommand(normalized, commands);
  if (matchedCmd) {
    return argumentSuggestions(trimmed, matchedCmd);
  }

  return commands
    .filter((cmd) => {
      if (!normalized) return true;
      const full = cmd.path.join(" ").toLowerCase();
      return full.startsWith(normalized) || full.includes(normalized.trim());
    })
    .map((cmd) => ({
      insert: `${cmd.path.join(" ")} `,
      label: cmd.path.join(" "),
      detail: cmd.about,
      risk: cmd.risk,
    }))
    .slice(0, MAX_SUGGESTIONS);
}

export function buildCommandTemplate(cmd: CliCommandSchema): string {
  const parts = [...cmd.path];
  for (const pos of cmd.positionals) {
    if (pos.required) {
      parts.push(`<${pos.valueName || pos.name}>`);
    }
  }
  if (cmd.mutation?.requiresReason) {
    parts.push('--reason ""');
  }
  return parts.join(" ");
}

/**
 * Where the cursor goes after a template is inserted: the first `<PLACEHOLDER>` is selected so
 * typing replaces it, or the caret sits inside the first `""`.
 */
export function firstPlaceholderRange(text: string): [number, number] | null {
  const match = PLACEHOLDER_REGEX.exec(text);
  if (!match) return null;
  if (match[0] === '""') {
    return [match.index + 1, match.index + 1];
  }
  return [match.index, match.index + match[0].length];
}

export function filterCommands(
  commands: readonly CliCommandSchema[],
  query: string,
): CliCommandSchema[] {
  const needle = query.trim().toLowerCase();
  if (!needle) return [...commands];
  return commands.filter(
    (cmd) =>
      cmd.path.join(" ").toLowerCase().includes(needle) ||
      cmd.about.toLowerCase().includes(needle) ||
      cmd.actionId.toLowerCase().includes(needle),
  );
}

export function groupCommands(
  commands: readonly CliCommandSchema[],
): Array<[string, CliCommandSchema[]]> {
  const map = new Map<string, CliCommandSchema[]>();
  for (const cmd of commands) {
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
}

export function needsAdminApi(cmd: CliCommandSchema): boolean {
  return cmd.executionMode === "remote_mtls";
}
