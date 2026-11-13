import { describe, expect, it } from "vitest";
import { replacedKeys, roundToFrame, snapOffset } from "./snapping";

const base = { anchor: 1000, picked: [1000], targets: [], pxPerMs: 0.5, frameOnly: false };

describe("roundToFrame", () => {
  it("lands on whole frames and never below 0", () => {
    expect(roundToFrame(0)).toBe(0);
    expect(roundToFrame(16)).toBe(0);
    expect(roundToFrame(17)).toBe(33);
    expect(roundToFrame(1010)).toBe(1000);
    expect(roundToFrame(-50)).toBe(0);
  });
});

describe("snapOffset", () => {
  it("snaps the dragged key to whole frames", () => {
    expect(snapOffset({ ...base, raw: -490 })).toEqual({ offset: -500, guide: null });
    expect(snapOffset({ ...base, raw: 20 })).toEqual({ offset: 33, guide: null });
  });

  it("snaps to the playhead or another key within 6 px", () => {
    // 6 px at 0.5 px/ms is 12 ms.
    expect(snapOffset({ ...base, raw: -490, targets: [520] })).toEqual({ offset: -480, guide: 520 });
    expect(snapOffset({ ...base, raw: -490, targets: [540] })).toEqual({ offset: -500, guide: null });
  });

  it("any dragged key can snap, not only the one under the pointer", () => {
    const result = snapOffset({ ...base, picked: [200, 1000], raw: 95, targets: [300] });
    expect(result).toEqual({ offset: 100, guide: 300 });
  });

  it("Shift snaps to frames only", () => {
    expect(snapOffset({ ...base, raw: -490, targets: [520], frameOnly: true })).toEqual({
      offset: -500,
      guide: null,
    });
  });

  it("no dragged key goes below 0", () => {
    expect(snapOffset({ ...base, picked: [400, 1000], raw: -900 })).toEqual({ offset: -400, guide: null });
    expect(snapOffset({ ...base, raw: -5000 })).toEqual({ offset: -1000, guide: null });
  });
});

describe("replacedKeys", () => {
  const kept = [
    { element: "rect1", property: "opacity", at: 0 },
    { element: "rect1", property: "x", at: 500 },
  ];
  it("finds a kept key that a dragged key lands on, on the same track only", () => {
    expect(replacedKeys([{ element: "rect1", property: "opacity", at: 0 }], kept)).toEqual([kept[0]]);
    expect(replacedKeys([{ element: "rect1", property: "x", at: 0 }], kept)).toEqual([]);
    expect(replacedKeys([{ element: "rect2", property: "opacity", at: 0 }], kept)).toEqual([]);
  });
  it("finds nothing when no dragged key lands on a kept one", () => {
    expect(replacedKeys([{ element: "rect1", property: "x", at: 533 }], kept)).toEqual([]);
  });
});
