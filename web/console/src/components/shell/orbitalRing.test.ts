import { describe, expect, it } from "vitest";
import {
  advanceRing,
  initialRingPosition,
  isEditableTarget,
  normalizeIndex,
  shortestSignedDelta,
} from "./orbitalRing";

describe("normalizeIndex", () => {
  it("wraps negative and overflowing indices into the ring", () => {
    expect(normalizeIndex(-1, 5)).toBe(4);
    expect(normalizeIndex(5, 5)).toBe(0);
    expect(normalizeIndex(12, 5)).toBe(2);
  });

  it("returns zero for an empty ring", () => {
    expect(normalizeIndex(3, 0)).toBe(0);
  });
});

describe("shortestSignedDelta", () => {
  it("takes the short arc across the wrap", () => {
    expect(shortestSignedDelta(0, 4, 5)).toBe(1);
    expect(shortestSignedDelta(4, 0, 5)).toBe(-1);
    expect(shortestSignedDelta(2, 0, 5)).toBe(2);
    expect(shortestSignedDelta(3, 0, 5)).toBe(-2);
  });

  it("is zero for the same index and an empty ring", () => {
    expect(shortestSignedDelta(2, 2, 5)).toBe(0);
    expect(shortestSignedDelta(1, 0, 0)).toBe(0);
  });
});

describe("advanceRing", () => {
  it("moves forward from the last workspace to the first on an explicit step", () => {
    const next = advanceRing(initialRingPosition(4), 0, 5, 1);

    expect(next).toEqual({ active: 0, previous: 4, direction: 1, turn: 5 });
  });

  it("moves backward from the first workspace to the last on an explicit step", () => {
    const next = advanceRing(initialRingPosition(0), 4, 5, -1);

    expect(next).toEqual({ active: 4, previous: 0, direction: -1, turn: -1 });
  });

  it("uses the shortest arc for a direct jump", () => {
    const next = advanceRing(initialRingPosition(1), 4, 5);

    expect(next.direction).toBe(-1);
    expect(next.turn).toBe(-1);
  });

  it("keeps the same position when the target is already active", () => {
    const start = initialRingPosition(2);

    expect(advanceRing(start, 2, 5, 1)).toBe(start);
  });

  it("accumulates the turn so the compass never spins backwards", () => {
    let position = initialRingPosition(0);
    for (let step = 1; step <= 6; step += 1) {
      position = advanceRing(position, step, 5, 1);
    }

    expect(position.active).toBe(1);
    expect(position.turn).toBe(6);
  });
});

describe("isEditableTarget", () => {
  it("recognises form fields", () => {
    expect(isEditableTarget(document.createElement("input"))).toBe(true);
    expect(isEditableTarget(document.createElement("textarea"))).toBe(true);
    expect(isEditableTarget(document.createElement("button"))).toBe(false);
    expect(isEditableTarget(null)).toBe(false);
  });
});
