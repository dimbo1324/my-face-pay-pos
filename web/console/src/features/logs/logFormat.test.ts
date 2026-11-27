import { describe, expect, it } from "vitest";
import {
  buildServiceOptions,
  formatLogTime,
  nextRowIndex,
  PIPELINE_SERVICES,
  severityStyle,
} from "./logFormat";

describe("formatLogTime", () => {
  it("renders hours to milliseconds and passes through unparsable input", () => {
    expect(formatLogTime("2026-11-26T12:34:56.789Z")).toMatch(/^\d{2}:\d{2}:\d{2}\.789$/);
    expect(formatLogTime("garbage")).toBe("garbage");
  });
});

describe("severityStyle", () => {
  it("uses danger, warning, info and muted tokens", () => {
    expect(severityStyle("fatal").fg).toBe("var(--status-danger)");
    expect(severityStyle("warning").fg).toBe("var(--status-warning)");
    expect(severityStyle("INFO").fg).toBe("var(--status-info)");
    expect(severityStyle("DEBUG").fg).toBe("var(--fg-muted)");
  });
});

describe("buildServiceOptions", () => {
  it("keeps the pipeline services first and appends unknown ones once", () => {
    const options = buildServiceOptions(["gateway", "xtask", "", "xtask"]);
    expect(options.slice(0, PIPELINE_SERVICES.length)).toEqual([...PIPELINE_SERVICES]);
    expect(options.filter((o) => o === "xtask")).toHaveLength(1);
    expect(options).not.toContain("");
  });
});

describe("nextRowIndex", () => {
  it("moves and clamps within the list", () => {
    expect(nextRowIndex("ArrowDown", -1, 5, 3)).toBe(1);
    expect(nextRowIndex("ArrowDown", 4, 5, 3)).toBe(4);
    expect(nextRowIndex("ArrowUp", 0, 5, 3)).toBe(0);
    expect(nextRowIndex("PageDown", 1, 5, 3)).toBe(4);
    expect(nextRowIndex("PageUp", 4, 5, 3)).toBe(1);
    expect(nextRowIndex("Home", 3, 5, 3)).toBe(0);
    expect(nextRowIndex("End", 0, 5, 3)).toBe(4);
    expect(nextRowIndex("x", 2, 5, 3)).toBe(2);
    expect(nextRowIndex("ArrowDown", 0, 0, 3)).toBe(-1);
  });
});
