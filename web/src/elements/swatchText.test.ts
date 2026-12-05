import { describe, expect, it } from "vitest";
import { swatchText } from "./swatchText";

describe("swatchText", () => {
  const stroke = { color: "#ff0000", width: 3, dash: [] as number[] };
  it("names a shape's fill and stroke", () => {
    expect(
      swatchText({ type: "shape", gradient: null, fill: "#3fa34d", stroke: { color: "#222222", width: 2, dash: [] } }),
    ).toBe("fill #3fa34d · stroke #222222 2px");
    expect(swatchText({ type: "shape", gradient: null, fill: null, stroke })).toBe(
      "no fill · stroke #ff0000 3px",
    );
    expect(swatchText({ type: "shape", gradient: null, fill: "#000000", stroke: null })).toBe(
      "fill #000000 · no stroke",
    );
    expect(swatchText({ type: "shape", gradient: null, fill: null, stroke: null })).toBe("no fill · no stroke");
  });
  it("names a dash pattern after the width", () => {
    const dashed = { color: "#222222", width: 2, dash: [12, 6] };
    expect(swatchText({ type: "shape", gradient: null, fill: "#3fa34d", stroke: dashed })).toBe(
      "fill #3fa34d · stroke #222222 2px dashed 12 6",
    );
  });
  it("keeps a fractional width", () => {
    expect(swatchText({ type: "shape", gradient: null, fill: null, stroke: { ...stroke, width: 1.5 } })).toBe(
      "no fill · stroke #ff0000 1.5px",
    );
  });
  it("names a gradient's angle and stops, shortened past three", () => {
    const gradient = (stops: [number, string][], angle = 90) => ({ angle, stops });
    expect(
      swatchText({
        type: "shape",
        fill: "#ff6347",
        stroke: { color: "#222222", width: 2, dash: [] },
        gradient: gradient([
          [0, "#ff6347"],
          [1, "#ffd700"],
        ]),
      }),
    ).toBe("fill gradient 90° #ff6347 → #ffd700 · stroke #222222 2px");
    const five = gradient(
      [0, 0.25, 0.5, 0.75, 1].map((p, i) => [p, i === 4 ? "#ffffff" : "#000000"] as [number, string]),
      0,
    );
    expect(swatchText({ type: "shape", fill: "#000000", stroke: null, gradient: five })).toBe(
      "fill gradient 0° #000000 → … → #ffffff (5 stops) · no stroke",
    );
  });
  it("names the color of text and code", () => {
    expect(swatchText({ type: "ink", color: "#33aa55" })).toBe("color #33aa55");
  });
});
