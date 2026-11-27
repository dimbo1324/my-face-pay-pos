import type { LogEntry } from "@/api/types";

export interface LogTabState {
  id: string;
  title: string;
  category: string;
  service: string;
  level: string;
  search: string;
  requestId: string;
  file: string;
  bookmarksOnly: boolean;
  paused: boolean;
  pausedSnapshot: LogEntry[];
  bufferedCount: number;
  autoScroll: boolean;
}

export interface HighlightSegment {
  text: string;
  match: boolean;
}

export interface ParsedSearch {
  regex: RegExp | null;
  needle: string;
  error: string | null;
}

export const MAX_TAB_TITLE_LENGTH = 32;

const SEVERITY_RANK: Record<string, number> = {
  TRACE: 0,
  DEBUG: 1,
  INFO: 2,
  WARN: 3,
  WARNING: 3,
  ERROR: 4,
  FATAL: 4,
};

const STORAGE_ALIASES = new Set(["qdrant", "postgres", "storage"]);
const REGEX_FLAGS_PATTERN = /^[dgimsuvy]*$/;

export function createDefaultTab(
  id: string,
  title: string,
  overrides: Partial<LogTabState> = {},
): LogTabState {
  return {
    id,
    title,
    category: "all",
    service: "all",
    level: "all",
    search: "",
    requestId: "",
    file: "",
    bookmarksOnly: false,
    paused: false,
    pausedSnapshot: [],
    bufferedCount: 0,
    autoScroll: true,
    ...overrides,
  };
}

export function normalizeTabTitle(raw: string): string | null {
  const collapsed = raw.replace(/\s+/g, " ").trim();
  if (!collapsed) return null;
  return collapsed.slice(0, MAX_TAB_TITLE_LENGTH);
}

export function severityRank(level: string): number {
  return SEVERITY_RANK[level.trim().toUpperCase()] ?? 2;
}

function describeRegexError(message: string): string {
  const detail = message.replace(/^Invalid regular expression:\s*/i, "");
  const reason = detail.lastIndexOf(": ");
  return reason >= 0 ? detail.slice(reason + 2) : detail;
}

export function parseSearchQuery(raw: string): ParsedSearch | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;

  if (trimmed.startsWith("/") && trimmed.length > 2) {
    const lastSlash = trimmed.lastIndexOf("/");
    if (lastSlash > 0) {
      const pattern = trimmed.slice(1, lastSlash);
      const flagsRaw = trimmed.slice(lastSlash + 1);
      if (REGEX_FLAGS_PATTERN.test(flagsRaw)) {
        const flags = flagsRaw.includes("i") ? flagsRaw : `${flagsRaw}i`;
        try {
          return { regex: new RegExp(pattern, flags.replace(/g/g, "")), needle: "", error: null };
        } catch (err) {
          return {
            regex: null,
            needle: "",
            error: err instanceof Error ? describeRegexError(err.message) : "invalid pattern",
          };
        }
      }
    }
  }

  return { regex: null, needle: trimmed.toLowerCase(), error: null };
}

export function searchQueryError(raw: string): string | null {
  return parseSearchQuery(raw)?.error ?? null;
}

export function hasActiveFilters(tab: LogTabState): boolean {
  return (
    tab.bookmarksOnly ||
    (tab.category !== "" && tab.category !== "all") ||
    (tab.service.trim() !== "" && tab.service !== "all") ||
    (tab.level !== "" && tab.level !== "all") ||
    tab.search.trim() !== "" ||
    tab.requestId.trim() !== "" ||
    tab.file.trim() !== ""
  );
}

function matchesTextValue(value: string | null | undefined, parsed: ParsedSearch): boolean {
  if (!value) return false;
  if (parsed.regex) {
    return parsed.regex.test(value);
  }
  return value.toLowerCase().includes(parsed.needle);
}

function matchesServiceFilter(entry: LogEntry, normalized: string): boolean {
  if (!normalized || normalized === "all") return true;

  const entryService = entry.service.toLowerCase();
  const entryNode = entry.node.toLowerCase();

  if (normalized === "storage") {
    return (
      STORAGE_ALIASES.has(entryService) ||
      STORAGE_ALIASES.has(entryNode) ||
      entryService.includes("qdrant") ||
      entryService.includes("postgres")
    );
  }

  return entryService === normalized || entryNode === normalized;
}

function matchesSearch(entry: LogEntry, parsed: ParsedSearch): boolean {
  const basicMatch =
    matchesTextValue(entry.message, parsed) ||
    matchesTextValue(entry.target, parsed) ||
    matchesTextValue(entry.service, parsed) ||
    matchesTextValue(entry.node, parsed) ||
    matchesTextValue(entry.request_id, parsed) ||
    matchesTextValue(entry.span, parsed) ||
    matchesTextValue(entry.decision, parsed) ||
    matchesTextValue(entry.outcome, parsed) ||
    matchesTextValue(entry.file_path, parsed);
  if (basicMatch) return true;

  for (const [key, value] of Object.entries(entry.fields)) {
    if (matchesTextValue(key, parsed) || matchesTextValue(value, parsed)) {
      return true;
    }
  }
  return false;
}

export function compileTabFilter(
  tab: LogTabState,
  bookmarks: ReadonlySet<number>,
): (entry: LogEntry) => boolean {
  const parsedSearch = parseSearchQuery(tab.search);
  if (parsedSearch?.error) {
    return () => false;
  }

  const category = tab.category && tab.category !== "all" ? tab.category.toLowerCase() : null;
  const service = tab.service.trim().toLowerCase();
  const minRank = tab.level && tab.level !== "all" ? severityRank(tab.level) : null;
  const requestNeedle = tab.requestId.trim().toLowerCase();
  const fileNeedle = tab.file.trim().toLowerCase();

  return (entry) => {
    if (tab.bookmarksOnly && !bookmarks.has(entry.id)) return false;
    if (category !== null && entry.category.toLowerCase() !== category) return false;
    if (!matchesServiceFilter(entry, service)) return false;
    if (minRank !== null && severityRank(entry.level) < minRank) return false;
    if (requestNeedle && !entry.request_id?.toLowerCase().includes(requestNeedle)) return false;
    if (fileNeedle && !entry.file_path.toLowerCase().includes(fileNeedle)) return false;
    if (parsedSearch && !matchesSearch(entry, parsedSearch)) return false;
    return true;
  };
}

export function matchesLogTab(
  entry: LogEntry,
  tab: LogTabState,
  bookmarks: ReadonlySet<number>,
): boolean {
  return compileTabFilter(tab, bookmarks)(entry);
}

export function filterEntriesForTab(
  entries: readonly LogEntry[],
  tab: LogTabState,
  bookmarks: ReadonlySet<number>,
): LogEntry[] {
  const source = tab.paused ? tab.pausedSnapshot : entries;
  return source.filter(compileTabFilter(tab, bookmarks));
}

function segmentRegex(text: string, regex: RegExp): HighlightSegment[] {
  const flags = regex.flags.includes("g") ? regex.flags : `${regex.flags}g`;
  const globalRe = new RegExp(regex.source, flags);
  const segments: HighlightSegment[] = [];
  let lastIndex = 0;
  let match: RegExpExecArray | null = globalRe.exec(text);

  while (match !== null) {
    const start = match.index;
    const matchedText = match[0];
    if (matchedText.length === 0) {
      globalRe.lastIndex += 1;
      match = globalRe.exec(text);
      continue;
    }
    if (start > lastIndex) {
      segments.push({ text: text.slice(lastIndex, start), match: false });
    }
    segments.push({ text: matchedText, match: true });
    lastIndex = start + matchedText.length;
    match = globalRe.exec(text);
  }

  if (lastIndex < text.length) {
    segments.push({ text: text.slice(lastIndex), match: false });
  }
  return segments.length > 0 ? segments : [{ text, match: false }];
}

function segmentNeedle(text: string, needle: string): HighlightSegment[] {
  const lower = text.toLowerCase();
  const segments: HighlightSegment[] = [];
  let cursor = 0;
  let found = lower.indexOf(needle, cursor);

  while (found !== -1) {
    if (found > cursor) {
      segments.push({ text: text.slice(cursor, found), match: false });
    }
    segments.push({ text: text.slice(found, found + needle.length), match: true });
    cursor = found + needle.length;
    found = lower.indexOf(needle, cursor);
  }

  if (cursor < text.length) {
    segments.push({ text: text.slice(cursor), match: false });
  }
  return segments.length > 0 ? segments : [{ text, match: false }];
}

export function segmentHighlight(text: string, search: string): HighlightSegment[] {
  if (!text) return [{ text: "", match: false }];
  const parsed = parseSearchQuery(search);
  if (!parsed || parsed.error) return [{ text, match: false }];
  if (parsed.regex) return segmentRegex(text, parsed.regex);
  if (!parsed.needle) return [{ text, match: false }];
  return segmentNeedle(text, parsed.needle);
}

export function mergeEntriesRingBuffer(
  existing: readonly LogEntry[],
  incoming: readonly LogEntry[],
  maxSize = 6000,
): LogEntry[] {
  if (incoming.length === 0) return existing as LogEntry[];

  const lastExistingId = existing.length > 0 ? (existing[existing.length - 1]?.id ?? -1) : -1;
  let appendOnly = true;
  let previousId = lastExistingId;
  for (const entry of incoming) {
    if (entry.id <= previousId) {
      appendOnly = false;
      break;
    }
    previousId = entry.id;
  }

  let merged: LogEntry[];
  if (appendOnly) {
    merged = existing.concat(incoming);
  } else {
    const map = new Map<number, LogEntry>();
    for (const entry of existing) {
      map.set(entry.id, entry);
    }
    for (const entry of incoming) {
      map.set(entry.id, entry);
    }
    merged = Array.from(map.values()).sort((a, b) => a.id - b.id);
  }

  if (merged.length > maxSize) {
    return merged.slice(merged.length - maxSize);
  }
  return merged;
}
