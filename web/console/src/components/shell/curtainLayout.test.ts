import { describe, expect, it } from "vitest";
import { autoCollapse, type CurtainBounds, resolveDrag, restoreRatio } from "./curtainLayout";

const BOUNDS: CurtainBounds = {
  stagePx: 1000,
  minFirstPx: 250,
  minSecondPx: 300,
  minRatio: 10,
  maxRatio: 90,
};

describe("resolveDrag", () => {
  it("clamps a pane at its minimum width before the collapse zone", () => {
    expect(resolveDrag(23, BOUNDS)).toEqual({ ratio: 25, collapse: null, snapped: false });
    expect(resolveDrag(72, BOUNDS)).toEqual({ ratio: 70, collapse: null, snapped: false });
  });

  it("enters the collapse zone past the minimum width", () => {
    expect(resolveDrag(15, BOUNDS)).toEqual({ ratio: 25, collapse: "first", snapped: false });
    expect(resolveDrag(85, BOUNDS)).toEqual({ ratio: 70, collapse: "second", snapped: false });
  });

  it("snaps to the centre", () => {
    expect(resolveDrag(51, BOUNDS)).toEqual({ ratio: 50, collapse: null, snapped: true });
  });
});

describe("autoCollapse", () => {
  it("keeps both panes when they fit and collapses the narrower one otherwise", () => {
    expect(autoCollapse(30, BOUNDS)).toBeNull();
    expect(autoCollapse(30, { ...BOUNDS, stagePx: 500 })).toBe("first");
    expect(autoCollapse(60, { ...BOUNDS, stagePx: 500 })).toBe("second");
  });
});

describe("restoreRatio", () => {
  it("brings a stored ratio back inside the pane minimums", () => {
    expect(restoreRatio(12, BOUNDS)).toBe(25);
    expect(restoreRatio(40, BOUNDS)).toBe(40);
  });
});
