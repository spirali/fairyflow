import { describe, expect, it } from "vitest";
import { parseFrame } from "../connection/client";
import { cameraFrameHit, fitSlide, handleAt, resizeCursor, toSlide } from "./geometry";

describe("fitSlide", () => {
  it("is limited by width in a tall area", () => {
    expect(fitSlide(848, 1000, [1920, 1080])).toEqual({ width: 800, height: 450 });
  });
  it("is limited by height in a wide area", () => {
    expect(fitSlide(4000, 498, [1920, 1080])).toEqual({ width: 800, height: 450 });
  });
  it("never collapses to nothing", () => {
    expect(fitSlide(0, 0, [1920, 1080]).width).toBeGreaterThan(0);
  });
});

describe("toSlide", () => {
  it("scales to logical pixels", () => {
    expect(toSlide(100, 50, 960, [1920, 1080])).toEqual({ x: 200, y: 100 });
  });
});

describe("parseFrame", () => {
  it("reads the header in the contract's order", () => {
    const buffer = new ArrayBuffer(28);
    const view = new DataView(buffer);
    [7, 10, 20, 1, 1, 2].forEach((value, i) => view.setUint32(i * 4, value, true));
    const frame = parseFrame(buffer);
    expect(frame).toMatchObject({ seq: 7, x: 10, y: 20, width: 1, height: 1, remaining: 2 });
    expect(frame.pixels.length).toBe(4);
  });
});

describe("resize handles", () => {
  // tl, t, tr, r, br, b, bl, l of a 100 x 50 box at (10, 10).
  const handles: [number, number][] = [
    [10, 10],
    [60, 10],
    [110, 10],
    [110, 35],
    [110, 60],
    [60, 60],
    [10, 60],
    [10, 35],
  ];

  it("finds the nearest handle within reach", () => {
    expect(handleAt(handles, { x: 112, y: 36 }, 8)).toBe(3);
    expect(handleAt(handles, { x: 60, y: 35 }, 8)).toBeNull();
  });

  it("picks the cursor from where the handle lies", () => {
    expect(handles.map((_, i) => resizeCursor(handles, i))).toEqual([
      "nwse-resize",
      "ns-resize",
      "nesw-resize",
      "ew-resize",
      "nwse-resize",
      "ns-resize",
      "nesw-resize",
      "ew-resize",
    ]);
  });
});

describe("cameraFrameHit", () => {
  const frame = {
    corners: [
      [200, 150],
      [400, 150],
      [400, 250],
      [200, 250],
    ] as const,
    handle: [376, 226] as const,
    label: "2×",
  };
  it("finds the handle first, then the border and the label chip", () => {
    expect(cameraFrameHit(frame, { x: 378, y: 228 }, 1)).toBe("handle");
    expect(cameraFrameHit(frame, { x: 300, y: 152 }, 1)).toBe("border");
    expect(cameraFrameHit(frame, { x: 210, y: 140 }, 1)).toBe("label");
  });
  it("finds nothing inside the frame or far from it", () => {
    expect(cameraFrameHit(frame, { x: 300, y: 200 }, 1)).toBeNull();
    expect(cameraFrameHit(frame, { x: 900, y: 900 }, 1)).toBeNull();
  });
  it("reaches as far in slide units as the screen pixels say", () => {
    expect(cameraFrameHit(frame, { x: 300, y: 160 }, 1)).toBeNull();
    expect(cameraFrameHit(frame, { x: 300, y: 160 }, 2)).toBe("border");
  });
});
