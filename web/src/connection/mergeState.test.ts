import { describe, expect, it } from "vitest";
import { changedFields } from "./mergeState";

describe("state messages (feature 024, FR-009a)", () => {
  const current = {
    tree: [{ id: "rect1", children: [] }],
    scenes: [{ id: "a", name: "a" }],
    resolution: [1920, 1080],
    selection: ["rect1"],
  };

  it("keeps fields whose value did not change", () => {
    const next = {
      tree: [{ id: "rect1", children: [] }],
      scenes: [{ id: "a", name: "a" }],
      resolution: [1920, 1080],
      selection: ["rect2"],
    };
    expect(changedFields(current, next)).toEqual({ selection: ["rect2"] });
  });

  it("returns nothing for an identical message", () => {
    expect(changedFields(current, structuredClone(current))).toEqual({});
  });
});
