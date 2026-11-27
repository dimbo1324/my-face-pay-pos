import type {
  CliCommandSchema,
  CliExecutionMode,
  CliMutationMeta,
  CliOptionSchema,
  CliPositionalSchema,
  CliSchema,
} from "./types";

export class CliSchemaError extends Error {
  constructor(message: string) {
    super(message);
    this.name = "CliSchemaError";
  }
}

type JsonRecord = Record<string, unknown>;

const EXECUTION_MODES: ReadonlyArray<CliExecutionMode> = [
  "local",
  "health_probe",
  "hybrid",
  "remote_mtls",
];

function isRecord(value: unknown): value is JsonRecord {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function str(value: unknown, fallback = ""): string {
  return typeof value === "string" ? value : fallback;
}

function nullableStr(value: unknown): string | null {
  return typeof value === "string" && value.length > 0 ? value : null;
}

function bool(value: unknown, fallback: boolean): boolean {
  return typeof value === "boolean" ? value : fallback;
}

function strList(value: unknown): string[] {
  return Array.isArray(value)
    ? value.filter((item): item is string => typeof item === "string")
    : [];
}

function parseOption(raw: unknown): CliOptionSchema | null {
  if (!isRecord(raw)) return null;
  const long = nullableStr(raw.long);
  const short = nullableStr(raw.short);
  if (!long && !short) return null;
  return {
    id: str(raw.id, long ?? short ?? ""),
    long,
    short,
    takesValue: bool(raw.takesValue, nullableStr(raw.valueName) !== null),
    valueName: nullableStr(raw.valueName),
    env: nullableStr(raw.env),
    defaultValues: strList(raw.defaultValues),
    help: str(raw.help),
    possibleValues: strList(raw.possibleValues),
    required: bool(raw.required, false),
    repeatable: bool(raw.repeatable, false),
    webBlocked: bool(raw.webBlocked, false),
  };
}

function parsePositional(raw: unknown): CliPositionalSchema | null {
  if (!isRecord(raw)) return null;
  const name = str(raw.name);
  if (!name) return null;
  return {
    name,
    valueName: str(raw.valueName, name.toUpperCase()),
    required: bool(raw.required, false),
    help: str(raw.help),
    possibleValues: strList(raw.possibleValues),
  };
}

function parseMutation(raw: unknown): CliMutationMeta | null {
  if (!isRecord(raw)) return null;
  const irreversible = bool(raw.irreversible, true);
  return {
    requiresReason: bool(raw.requiresReason, true),
    supportsDryRun: bool(raw.supportsDryRun, false),
    irreversible,
    confirmKind: raw.confirmKind === "confirm" && !irreversible ? "confirm" : "short_target",
  };
}

function parseRisk(raw: unknown): CliCommandSchema["risk"] {
  return raw === "read" || raw === "mut" ? raw : "confirm";
}

function parseMode(raw: unknown): CliExecutionMode {
  return EXECUTION_MODES.find((mode) => mode === raw) ?? "remote_mtls";
}

function parseCommand(raw: unknown): CliCommandSchema | null {
  if (!isRecord(raw)) return null;
  const path = strList(raw.path).filter((segment) => segment.length > 0);
  if (path.length === 0) return null;
  return {
    path,
    actionId: str(raw.actionId, path.join(".")),
    group: str(raw.group, path[0] ?? "system"),
    about: str(raw.about),
    usage: str(raw.usage),
    positionals: Array.isArray(raw.positionals)
      ? raw.positionals.map(parsePositional).filter((p): p is CliPositionalSchema => p !== null)
      : [],
    options: Array.isArray(raw.options)
      ? raw.options.map(parseOption).filter((o): o is CliOptionSchema => o !== null)
      : [],
    executionMode: parseMode(raw.executionMode),
    gatewayImplemented: bool(raw.gatewayImplemented, false),
    risk: parseRisk(raw.risk),
    mutation: parseMutation(raw.mutation),
    webAllowed: bool(raw.webAllowed, false),
    webBlockedFlags: strList(raw.webBlockedFlags),
  };
}

/**
 * Validates `GET /api/v1/cli/schema`. Unknown or missing safety fields fall back to the most
 * restrictive value (risk `confirm`, mode `remote_mtls`, not web-allowed), never to a looser one.
 */
export function parseCliSchema(raw: unknown): CliSchema {
  if (!isRecord(raw)) {
    throw new CliSchemaError("CLI schema response is not a JSON object");
  }
  if (!Array.isArray(raw.commands)) {
    throw new CliSchemaError("CLI schema response has no `commands` array");
  }
  return {
    binary: str(raw.binary, "facepay-admin"),
    version: str(raw.version),
    adminApiConfigured: bool(raw.adminApiConfigured, false),
    globalOptions: Array.isArray(raw.globalOptions)
      ? raw.globalOptions.map(parseOption).filter((o): o is CliOptionSchema => o !== null)
      : [],
    commands: raw.commands.map(parseCommand).filter((cmd): cmd is CliCommandSchema => cmd !== null),
  };
}
