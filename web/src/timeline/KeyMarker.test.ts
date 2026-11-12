import { describe, expect, it } from "vitest";
import { EASE_SHAPES } from "./KeyMarker";

describe("easing shapes", () => {
  it("every easing has its own shape", () => {
    const eases = ["linear", "ease-in", "ease-out", "ease-in-out", "step"];
    expect(Object.keys(EASE_SHAPES).sort()).toEqual([...eases].sort());
    expect(new Set(eases.map((e) => EASE_SHAPES[e])).size).toBe(eases.length);
  });
});
