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

export function severityRank(level: string): number {
  return SEVERITY_RANK[level.trim().toUpperCase()] ?? 2;
}

interface ParsedSearch {
  regex: RegExp | null;
  needle: string;
}

export function parseSearchQuery(raw: string): ParsedSearch | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;

  if (trimmed.startsWith("/") && trimmed.length > 2) {
    const lastSlash = trimmed.lastIndexOf("/");
    if (lastSlash > 0) {
      const pattern = trimmed.slice(1, lastSlash);
      const flagsRaw = trimmed.slice(lastSlash + 1);
      if (/^[dgimsuvy]*$/.test(flagsRaw)) {
        try {
          const flags = flagsRaw.includes("i") ? flagsRaw : `${flagsRaw}i`;
          return { regex: new RegExp(pattern, flags.replace(/g/g, "")), needle: "" };
        } catch {
          // Fall through to case-insensitive substring matching.
        }
      }
    }
  }

  return { regex: null, needle: trimmed.toLowerCase() };
}

function matchesTextValue(value: string | null | undefined, parsed: ParsedSearch): boolean {
  if (!value) return false;
  if (parsed.regex) {
    return parsed.regex.test(value);
  }
  return value.toLowerCase().includes(parsed.needle);
}

function matchesServiceFilter(entry: LogEntry, filter: string): boolean {
  const normalized = filter.trim().toLowerCase();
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

export function matchesLogTab(
  entry: LogEntry,
  tab: LogTabState,
  bookmarks: ReadonlySet<number>,
): boolean {
  if (tab.bookmarksOnly && !bookmarks.has(entry.id)) {
    return false;
  }

  if (tab.category && tab.category !== "all") {
    if (entry.category.toLowerCase() !== tab.category.toLowerCase()) {
      return false;
    }
  }

  if (!matchesServiceFilter(entry, tab.service)) {
    return false;
  }

  if (tab.level && tab.level !== "all") {
    if (severityRank(entry.level) < severityRank(tab.level)) {
      return false;
    }
  }

  if (tab.requestId.trim()) {
    const reqNeedle = tab.requestId.trim().toLowerCase();
    if (!entry.request_id?.toLowerCase().includes(reqNeedle)) {
      return false;
    }
  }

  if (tab.file.trim()) {
    if (!entry.file_path.toLowerCase().includes(tab.file.trim().toLowerCase())) {
      return false;
    }
  }

  const parsedSearch = parseSearchQuery(tab.search);
  if (parsedSearch) {
    const basicMatch =
      matchesTextValue(entry.message, parsedSearch) ||
      matchesTextValue(entry.target, parsedSearch) ||
      matchesTextValue(entry.service, parsedSearch) ||
      matchesTextValue(entry.node, parsedSearch) ||
      matchesTextValue(entry.request_id, parsedSearch) ||
      matchesTextValue(entry.span, parsedSearch) ||
      matchesTextValue(entry.decision, parsedSearch) ||
      matchesTextValue(entry.outcome, parsedSearch) ||
      matchesTextValue(entry.file_path, parsedSearch);

    if (!basicMatch) {
      let fieldMatch = false;
      for (const [k, v] of Object.entries(entry.fields)) {
        if (matchesTextValue(k, parsedSearch) || matchesTextValue(v, parsedSearch)) {
          fieldMatch = true;
          break;
        }
      }
      if (!fieldMatch) return false;
    }
  }

  return true;
}

export function filterEntriesForTab(
  entries: readonly LogEntry[],
  tab: LogTabState,
  bookmarks: ReadonlySet<number>,
): LogEntry[] {
  const source = tab.paused ? tab.pausedSnapshot : entries;
  return source.filter((entry) => matchesLogTab(entry, tab, bookmarks));
}

export function segmentHighlight(text: string, search: string): HighlightSegment[] {
  if (!text) return [{ text: "", match: false }];
  const parsed = parseSearchQuery(search);
  if (!parsed) return [{ text, match: false }];

  if (parsed.regex) {
    const flags = parsed.regex.flags.includes("g") ? parsed.regex.flags : `${parsed.regex.flags}g`;
    let globalRe: RegExp;
    try {
      globalRe = new RegExp(parsed.regex.source, flags);
    } catch {
      return [{ text, match: false }];
    }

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

  const lower = text.toLowerCase();
  const needle = parsed.needle;
  if (!needle) return [{ text, match: false }];

  const segments: HighlightSegment[] = [];
  let cursor = 0;
  let found = lower.indexOf(needle, cursor);

  while (found !== -1) {
    if (found > cursor) {
      segments.push({ text: text.slice(cursor, found), match: false });
    }
    segments.push({
      text: text.slice(found, found + needle.length),
      match: true,
    });
    cursor = found + needle.length;
    found = lower.indexOf(needle, cursor);
  }

  if (cursor < text.length) {
    segments.push({ text: text.slice(cursor), match: false });
  }
  return segments.length > 0 ? segments : [{ text, match: false }];
}

export function mergeEntriesRingBuffer(
  existing: readonly LogEntry[],
  incoming: readonly LogEntry[],
  maxSize = 6000,
): LogEntry[] {
  if (incoming.length === 0) return existing as LogEntry[];

  const map = new Map<number, LogEntry>();
  for (const entry of existing) {
    map.set(entry.id, entry);
  }
  for (const entry of incoming) {
    map.set(entry.id, entry);
  }

  const merged = Array.from(map.values()).sort((a, b) => a.id - b.id);
  if (merged.length > maxSize) {
    return merged.slice(merged.length - maxSize);
  }
  return merged;
}
