import { describe, expect, it } from "vitest";
import { swatchText } from "./swatchText";

describe("swatchText", () => {
  const stroke = { color: "#ff0000", width: 3, dash: [] as number[] };
  it("names a shape's fill and stroke", () => {
    expect(
      swatchText({ type: "shape", fill: "#3fa34d", stroke: { color: "#222222", width: 2, dash: [] } }),
    ).toBe("fill #3fa34d · stroke #222222 2px");
    expect(swatchText({ type: "shape", fill: null, stroke })).toBe(
      "no fill · stroke #ff0000 3px",
    );
    expect(swatchText({ type: "shape", fill: "#000000", stroke: null })).toBe(
      "fill #000000 · no stroke",
    );
    expect(swatchText({ type: "shape", fill: null, stroke: null })).toBe("no fill · no stroke");
  });
  it("names a dash pattern after the width", () => {
    const dashed = { color: "#222222", width: 2, dash: [12, 6] };
    expect(swatchText({ type: "shape", fill: "#3fa34d", stroke: dashed })).toBe(
      "fill #3fa34d · stroke #222222 2px dashed 12 6",
    );
  });
  it("keeps a fractional width", () => {
    expect(swatchText({ type: "shape", fill: null, stroke: { ...stroke, width: 1.5 } })).toBe(
      "no fill · stroke #ff0000 1.5px",
    );
  });
  it("names the color of text and code", () => {
    expect(swatchText({ type: "ink", color: "#33aa55" })).toBe("color #33aa55");
  });
});
