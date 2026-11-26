import type { LogEntry, TerminalTabState } from "./types.ts";

export type SeverityCssModifier = "error" | "warn" | "info" | "debug" | "trace";

export const SEVERITY_RANK = {
  TRACE: 0,
  DEBUG: 1,
  INFO: 2,
  WARN: 3,
  ERROR: 4,
} as const;

const REGEX_LITERAL_PATTERN = /^\/(.+)\/([gimsuy]*)$/;

type SearchMatcher = (haystack: string) => boolean;

function compileSearchMatcher(rawQuery: string): SearchMatcher | null {
  const trimmed = rawQuery.trim();
  if (trimmed.length === 0) {
    return null;
  }

  const regexMatch = REGEX_LITERAL_PATTERN.exec(trimmed);
  if (regexMatch !== null) {
    const pattern = regexMatch[1];
    const rawFlags = regexMatch[2] ?? "";

    if (pattern !== undefined) {
      const safeFlags = rawFlags.replace(/g/g, "") || "i";
      try {
        const compiled = new RegExp(pattern, safeFlags);
        return (haystack: string): boolean => compiled.test(haystack);
      } catch {
        const fallbackNeedle = trimmed.toLowerCase();
        return (haystack: string): boolean => haystack.toLowerCase().includes(fallbackNeedle);
      }
    }
  }

  const needle = trimmed.toLowerCase();
  return (haystack: string): boolean => haystack.toLowerCase().includes(needle);
}

function buildSearchHaystack(entry: LogEntry): string {
  const fieldPairs: string[] = [];
  for (const [key, value] of Object.entries(entry.fields)) {
    fieldPairs.push(`${key}=${value}`);
  }

  return [
    entry.message,
    entry.service,
    entry.node,
    entry.target,
    entry.request_id ?? "",
    entry.span ?? "",
    entry.decision ?? "",
    entry.outcome ?? "",
    entry.file_path,
    ...fieldPairs,
  ].join(" ");
}

function matchesServiceFilter(entry: LogEntry, normalizedService: string): boolean {
  const serviceLower = entry.service.toLowerCase();
  const nodeLower = entry.node.toLowerCase();

  if (normalizedService === "storage") {
    return (
      nodeLower === "qdrant" ||
      nodeLower === "postgres" ||
      nodeLower === "storage" ||
      serviceLower.includes("qdrant") ||
      serviceLower.includes("postgres") ||
      serviceLower.includes("storage")
    );
  }

  return (
    serviceLower === normalizedService ||
    nodeLower === normalizedService ||
    serviceLower.includes(normalizedService) ||
    nodeLower.includes(normalizedService)
  );
}

export class LogFilterEngine {
  public static severityRank(level: string): number {
    switch (level.trim().toUpperCase()) {
      case "TRACE":
      case "VERBOSE":
      case "V":
        return SEVERITY_RANK.TRACE;
      case "DEBUG":
      case "DBG":
      case "D":
        return SEVERITY_RANK.DEBUG;
      case "WARN":
      case "WARNING":
      case "W":
        return SEVERITY_RANK.WARN;
      case "ERROR":
      case "ERR":
      case "FATAL":
      case "FAIL":
      case "FAILED":
      case "E":
        return SEVERITY_RANK.ERROR;
      default:
        return SEVERITY_RANK.INFO;
    }
  }

  public static severityCssModifier(level: string): SeverityCssModifier {
    const rank = LogFilterEngine.severityRank(level);
    if (rank >= SEVERITY_RANK.ERROR) {
      return "error";
    }
    if (rank === SEVERITY_RANK.WARN) {
      return "warn";
    }
    if (rank === SEVERITY_RANK.DEBUG) {
      return "debug";
    }
    if (rank === SEVERITY_RANK.TRACE) {
      return "trace";
    }
    return "info";
  }

  public static filter(
    entries: readonly LogEntry[],
    tab: TerminalTabState,
    bookmarks: ReadonlySet<number>,
  ): readonly LogEntry[] {
    const normalizedService = tab.service.trim().toLowerCase();
    const hasServiceFilter = normalizedService.length > 0 && normalizedService !== "all";
    const minRank = tab.level === "ALL" ? -1 : LogFilterEngine.severityRank(tab.level);
    const requestNeedle = tab.requestId.trim().toLowerCase();
    const fileNeedle = tab.file.trim().toLowerCase();
    const searchMatcher = compileSearchMatcher(tab.search);

    const matched: LogEntry[] = [];

    for (const entry of entries) {
      if (tab.category !== "all" && entry.category !== tab.category) {
        continue;
      }

      if (hasServiceFilter && !matchesServiceFilter(entry, normalizedService)) {
        continue;
      }

      if (minRank >= 0 && LogFilterEngine.severityRank(entry.level) < minRank) {
        continue;
      }

      if (requestNeedle.length > 0) {
        const entryRequestId = entry.request_id?.toLowerCase() ?? "";
        if (!entryRequestId.includes(requestNeedle)) {
          continue;
        }
      }

      if (fileNeedle.length > 0 && !entry.file_path.toLowerCase().includes(fileNeedle)) {
        continue;
      }

      if (tab.bookmarksOnly && !bookmarks.has(entry.id)) {
        continue;
      }

      if (searchMatcher !== null && !searchMatcher(buildSearchHaystack(entry))) {
        continue;
      }

      matched.push(entry);
    }

    return matched;
  }
}
