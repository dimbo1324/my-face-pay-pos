import { describe, expect, it } from "vitest";
import { perimeterDashArray, perimeterRadius, perimeterState } from "./scrollPerimeter";

describe("perimeterState", () => {
  it("reports no overflow when the content fits", () => {
    expect(perimeterState({ scrollTop: 0, scrollHeight: 300, clientHeight: 300 })).toEqual({
      overflowing: false,
      fraction: 0,
    });
  });

  it("maps top, middle and bottom to empty, half and full", () => {
    const base = { scrollHeight: 1200, clientHeight: 200 };

    expect(perimeterState({ ...base, scrollTop: 0 }).fraction).toBe(0);
    expect(perimeterState({ ...base, scrollTop: 500 }).fraction).toBe(0.5);
    expect(perimeterState({ ...base, scrollTop: 999.6 }).fraction).toBe(1);
  });
});

describe("perimeterDashArray", () => {
  it("keeps a short stub at the top and the whole perimeter at the bottom", () => {
    expect(perimeterDashArray(0)).toBe("1.00 100");
    expect(perimeterDashArray(0.5)).toBe("50.00 100");
    expect(perimeterDashArray(1)).toBe("100.00 100");
  });
});

describe("perimeterRadius", () => {
  it("clamps the computed border radius to the box", () => {
    expect(perimeterRadius("12px", 200, 100)).toBe(12);
    expect(perimeterRadius("80px", 100, 40)).toBe(20);
    expect(perimeterRadius("", 100, 40)).toBe(0);
  });
});
