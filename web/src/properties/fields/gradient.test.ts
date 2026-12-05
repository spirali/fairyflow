import { describe, expect, it } from "vitest";
import { addStop, cssGradient, removeStop, type Stop } from "./gradient";

describe("addStop", () => {
  it("splits the largest gap between stops and copies the color before it", () => {
    const stops: Stop[] = [[0, "#000000"], [0.2, "#ff0000"], [1, "#ffffff"]];
    expect(addStop(stops)).toEqual([[0, "#000000"], [0.2, "#ff0000"], [0.6, "#ff0000"], [1, "#ffffff"]]);
  });
  it("counts the gaps at the ends", () => {
    expect(addStop([[0.6, "#111111"], [0.8, "#222222"]])).toEqual([
      [0.3, "#111111"],
      [0.6, "#111111"],
      [0.8, "#222222"],
    ]);
    expect(addStop([[0, "#111111"], [0.1, "#222222"]])).toEqual([
      [0, "#111111"],
      [0.1, "#222222"],
      [0.55, "#222222"],
    ]);
  });
  it("keeps a constant's name as the copied color", () => {
    expect(addStop([[0, "accent"], [1, "white"]])[1]).toEqual([0.5, "accent"]);
  });
});

describe("removeStop", () => {
  it("removes one stop but never the last", () => {
    expect(removeStop([[0, "a"], [1, "b"]], 0)).toEqual([[1, "b"]]);
    expect(removeStop([[0, "a"]], 0)).toEqual([[0, "a"]]);
  });
});

describe("cssGradient", () => {
  it("writes the angle and percentages", () => {
    expect(cssGradient([[0, "#ff6347"], [0.333333, "#ffd700"], [1, "#ffffff80"]], 90)).toBe(
      "linear-gradient(90deg, #ff6347 0%, #ffd700 33.3333%, #ffffff80 100%)",
    );
  });
  it("is a plain color for one stop", () => {
    expect(cssGradient([[0, "#ff6347"]], 45)).toBe("#ff6347");
  });
});
