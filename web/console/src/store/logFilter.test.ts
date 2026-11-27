import { describe, expect, it } from "vitest";
import { makeEntry, must } from "@/test/fixtures";
import {
  createDefaultTab,
  filterEntriesForTab,
  hasActiveFilters,
  matchesLogTab,
  mergeEntriesRingBuffer,
  normalizeTabTitle,
  parseSearchQuery,
  searchQueryError,
  segmentHighlight,
  severityRank,
} from "./logFilter";

const NO_BOOKMARKS = new Set<number>();

function tab(overrides: Parameters<typeof createDefaultTab>[2] = {}) {
  return createDefaultTab("t", "T", overrides);
}

describe("severityRank", () => {
  it("orders levels and treats unknown levels as INFO", () => {
    expect(severityRank("trace")).toBeLessThan(severityRank("DEBUG"));
    expect(severityRank("WARNING")).toBe(severityRank("WARN"));
    expect(severityRank(" fatal ")).toBe(severityRank("ERROR"));
    expect(severityRank("whatever")).toBe(severityRank("INFO"));
  });
});

describe("level filter", () => {
  const entries = ["TRACE", "DEBUG", "INFO", "WARN", "ERROR"].map((level, i) =>
    makeEntry(i + 1, { level }),
  );

  it("keeps everything for 'all'", () => {
    expect(filterEntriesForTab(entries, tab(), NO_BOOKMARKS)).toHaveLength(5);
  });

  it("keeps entries at or above the minimum level", () => {
    const levels = filterEntriesForTab(entries, tab({ level: "WARN" }), NO_BOOKMARKS).map(
      (e) => e.level,
    );
    expect(levels).toEqual(["WARN", "ERROR"]);
  });
});

describe("category and service filters", () => {
  const entries = [
    makeEntry(1, { category: "services", service: "gateway", node: "gateway" }),
    makeEntry(2, { category: "docker", service: "qdrant", node: "storage" }),
    makeEntry(3, { category: "android", service: "android-pos", node: "android-pos" }),
    makeEntry(4, { category: "services", service: "postgres-main", node: "db" }),
  ];

  it("matches the category case-insensitively", () => {
    const ids = filterEntriesForTab(entries, tab({ category: "DOCKER" }), NO_BOOKMARKS).map(
      (e) => e.id,
    );
    expect(ids).toEqual([2]);
  });

  it("matches a service by name or node", () => {
    expect(matchesLogTab(must(entries[0]), tab({ service: "gateway" }), NO_BOOKMARKS)).toBe(true);
    expect(matchesLogTab(must(entries[2]), tab({ service: "gateway" }), NO_BOOKMARKS)).toBe(false);
  });

  it("expands the storage alias to qdrant and postgres", () => {
    const ids = filterEntriesForTab(entries, tab({ service: "storage" }), NO_BOOKMARKS).map(
      (e) => e.id,
    );
    expect(ids).toEqual([2, 4]);
  });
});

describe("text and regex search", () => {
  const entries = [
    makeEntry(1, { message: "Payment APPROVED" }),
    makeEntry(2, { message: "liveness failed", fields: { reason: "spoof_detected" } }),
    makeEntry(3, { message: "other", request_id: "req-abc" }),
  ];

  it("matches plain text case-insensitively across message, fields and ids", () => {
    const ids = (search: string) =>
      filterEntriesForTab(entries, tab({ search }), NO_BOOKMARKS).map((e) => e.id);
    expect(ids("approved")).toEqual([1]);
    expect(ids("spoof")).toEqual([2]);
    expect(ids("REQ-ABC")).toEqual([3]);
  });

  it("supports /regex/flags syntax and is case-insensitive by default", () => {
    const parsed = parseSearchQuery("/pay(ment)?\\s+app/");
    expect(parsed?.regex?.flags).toContain("i");
    const ids = filterEntriesForTab(entries, tab({ search: "/^pay.*approved$/" }), NO_BOOKMARKS);
    expect(ids.map((e) => e.id)).toEqual([1]);
  });

  it("drops the g flag so repeated tests stay stable", () => {
    expect(parseSearchQuery("/a/g")?.regex?.flags).not.toContain("g");
  });

  it("reports an invalid regex and matches nothing", () => {
    expect(searchQueryError("/(unclosed/")).toBe("Unterminated group");
    expect(filterEntriesForTab(entries, tab({ search: "/(unclosed/" }), NO_BOOKMARKS)).toEqual([]);
  });

  it("treats unknown flags and a lone slash as plain text", () => {
    expect(parseSearchQuery("/a/zz")).toEqual({ regex: null, needle: "/a/zz", error: null });
    expect(parseSearchQuery("/")?.needle).toBe("/");
    expect(searchQueryError("plain")).toBeNull();
    expect(parseSearchQuery("   ")).toBeNull();
  });
});

describe("request, file and bookmark filters", () => {
  const entries = [
    makeEntry(1, { request_id: "req-111", file_path: "logs/a.jsonl" }),
    makeEntry(2, { request_id: null, file_path: "logs/b.jsonl" }),
  ];

  it("filters by request id substring and file path", () => {
    expect(filterEntriesForTab(entries, tab({ requestId: "111" }), NO_BOOKMARKS)).toHaveLength(1);
    expect(
      filterEntriesForTab(entries, tab({ file: "B.JSONL" }), NO_BOOKMARKS).map((e) => e.id),
    ).toEqual([2]);
  });

  it("keeps only bookmarked entries when bookmarksOnly is set", () => {
    const ids = filterEntriesForTab(entries, tab({ bookmarksOnly: true }), new Set([2])).map(
      (e) => e.id,
    );
    expect(ids).toEqual([2]);
  });

  it("reads the paused snapshot instead of live entries", () => {
    const paused = tab({ paused: true, pausedSnapshot: [must(entries[0])] });
    expect(filterEntriesForTab(entries, paused, NO_BOOKMARKS).map((e) => e.id)).toEqual([1]);
  });
});

describe("hasActiveFilters", () => {
  it("is false for a fresh tab and true once any filter is set", () => {
    expect(hasActiveFilters(tab())).toBe(false);
    expect(hasActiveFilters(tab({ level: "WARN" }))).toBe(true);
    expect(hasActiveFilters(tab({ search: "x" }))).toBe(true);
    expect(hasActiveFilters(tab({ bookmarksOnly: true }))).toBe(true);
    expect(hasActiveFilters(tab({ paused: true }))).toBe(false);
  });
});

describe("segmentHighlight", () => {
  it("splits plain text matches", () => {
    expect(segmentHighlight("Abc abc", "abc")).toEqual([
      { text: "Abc", match: true },
      { text: " ", match: false },
      { text: "abc", match: true },
    ]);
  });

  it("splits regex matches and survives empty matches", () => {
    expect(segmentHighlight("a1b22", "/\\d+/")).toEqual([
      { text: "a", match: false },
      { text: "1", match: true },
      { text: "b", match: false },
      { text: "22", match: true },
    ]);
    expect(segmentHighlight("abc", "/x*/")).toEqual([{ text: "abc", match: false }]);
  });

  it("returns the whole text for an invalid regex", () => {
    expect(segmentHighlight("abc", "/(/")).toEqual([{ text: "abc", match: false }]);
  });
});

describe("mergeEntriesRingBuffer", () => {
  it("appends in order on the fast path", () => {
    const merged = mergeEntriesRingBuffer([makeEntry(1)], [makeEntry(2), makeEntry(3)]);
    expect(merged.map((e) => e.id)).toEqual([1, 2, 3]);
  });

  it("deduplicates and sorts overlapping or out-of-order batches", () => {
    const merged = mergeEntriesRingBuffer(
      [makeEntry(1), makeEntry(3)],
      [makeEntry(3, { message: "updated" }), makeEntry(2)],
    );
    expect(merged.map((e) => e.id)).toEqual([1, 2, 3]);
    expect(merged[2]?.message).toBe("updated");
  });

  it("keeps only the newest entries beyond the capacity", () => {
    const existing = Array.from({ length: 6000 }, (_, i) => makeEntry(i + 1));
    const merged = mergeEntriesRingBuffer(existing, [makeEntry(6001), makeEntry(6002)], 6000);
    expect(merged).toHaveLength(6000);
    expect(merged[0]?.id).toBe(3);
    expect(merged[merged.length - 1]?.id).toBe(6002);
  });

  it("returns the same array when nothing arrives", () => {
    const existing = [makeEntry(1)];
    expect(mergeEntriesRingBuffer(existing, [])).toBe(existing);
  });
});

describe("normalizeTabTitle", () => {
  it("trims, collapses whitespace, caps length and rejects blanks", () => {
    expect(normalizeTabTitle("  my   tab ")).toBe("my tab");
    expect(normalizeTabTitle("   ")).toBeNull();
    expect(normalizeTabTitle("x".repeat(80))).toHaveLength(32);
  });
});
