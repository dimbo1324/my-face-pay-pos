import { buildSafeStorage } from "@/api/client";
import type { CliCommandSchema } from "@/api/types";

const HISTORY_STORAGE_KEY = "fp_cmd_history";
const MAX_HISTORY_ITEMS = 200;
const storage = buildSafeStorage();

const SECRET_FLAG_REGEX =
  /(--?(?:key|password|passwd|token|secret|api[-_]?key|private[-_]?key)(?:=|\s+))(?:"[^"]*"|'[^']*'|\S+)/gi;
const AGE_KEY_REGEX = /AGE-SECRET-KEY-[A-Z0-9]+/g;

export const WS_BACKOFF_MS: ReadonlyArray<number> = [1000, 2000, 5000, 15000];

export function scrubSensitiveCommand(line: string): string {
  return line
    .replace(AGE_KEY_REGEX, "AGE-SECRET-KEY-[REDACTED]")
    .replace(SECRET_FLAG_REGEX, "$1[REDACTED]");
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

export function buildAutocompleteSuggestions(
  input: string,
  commands: readonly CliCommandSchema[],
): AutocompleteSuggestion[] {
  const trimmed = input.trimStart();
  const normalized = trimmed.toLowerCase();

  // Check if user is typing a flag for an already matched command
  const matchedCmd = commands.find((cmd) => {
    const prefix = cmd.path.join(" ").toLowerCase();
    return normalized === prefix || normalized.startsWith(`${prefix} `);
  });

  if (matchedCmd && trimmed.includes(" ")) {
    const tokens = trimmed.split(/\s+/);
    const lastToken = tokens[tokens.length - 1] ?? "";
    const baseWithoutLast = trimmed.endsWith(" ") ? trimmed : `${tokens.slice(0, -1).join(" ")} `;

    return matchedCmd.options
      .filter((opt) => {
        const flag = opt.long ? `--${opt.long}` : opt.short ? `-${opt.short}` : "";
        if (!flag) return false;
        if (!lastToken || trimmed.endsWith(" ")) return !trimmed.includes(flag);
        return flag.toLowerCase().startsWith(lastToken.toLowerCase());
      })
      .map((opt) => {
        const flag = opt.long ? `--${opt.long}` : `-${opt.short ?? ""}`;
        const suffix = opt.valueName ? `${flag} ` : `${flag} `;
        return {
          insert: `${baseWithoutLast}${suffix}`,
          label: opt.valueName ? `${flag} <${opt.valueName}>` : flag,
          detail: opt.help,
        };
      })
      .slice(0, 10);
  }

  return commands
    .filter((cmd) => {
      if (!normalized) return true;
      const full = cmd.path.join(" ").toLowerCase();
      return full.includes(normalized) || cmd.about.toLowerCase().includes(normalized);
    })
    .map((cmd) => ({
      insert: `${cmd.path.join(" ")} `,
      label: cmd.path.join(" "),
      detail: cmd.about,
      risk: cmd.risk,
    }))
    .slice(0, 10);
}

export function buildCommandTemplate(cmd: CliCommandSchema): string {
  const parts = [...cmd.path];
  for (const pos of cmd.positionals) {
    if (pos.required) {
      parts.push(`<${pos.name}>`);
    }
  }
  if (cmd.mutation?.requiresReason) {
    parts.push('--reason ""');
  }
  return parts.join(" ");
}
