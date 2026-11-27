import { describe, expect, it } from "vitest";
import { ChromeEdgeDetector, EDGE_REVEAL_PX } from "./useChromeVisibility";

describe("ChromeEdgeDetector", () => {
  const detector = new ChromeEdgeDetector();

  it("treats the strip next to a hidden bar as the reveal zone", () => {
    expect(detector.zone(EDGE_REVEAL_PX, 900, 0, 0)).toEqual({ nearTop: true, nearBottom: false });
    expect(detector.zone(900 - EDGE_REVEAL_PX, 900, 0, 0)).toEqual({
      nearTop: false,
      nearBottom: true,
    });
  });

  it("keeps a shown bar and the strip beside it in the zone", () => {
    expect(detector.zone(60, 900, 50, 0).nearTop).toBe(true);
    expect(detector.zone(820, 900, 0, 64).nearBottom).toBe(true);
  });

  it("leaves the middle of the screen outside both zones", () => {
    expect(detector.zone(450, 900, 50, 64)).toEqual({ nearTop: false, nearBottom: false });
  });
});
