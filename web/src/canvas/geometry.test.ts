import { describe, expect, it } from "vitest";
import { parseFrame } from "../connection/client";
import { fitSlide, toSlide } from "./geometry";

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
