import { describe, expect, it } from "vitest";
import { changedFields, keepShared } from "./mergeState";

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

describe("messages resent whole on every frame (feature 024, FR-009a)", () => {
  const current = {
    ms: 10,
    overlay: { relations: [{ id: "a", from: [0, 0] }], placeholders: [] as number[] },
    bounds: [{ id: "rect1", x: 1 }, { id: "rect2", x: 2 }],
  };

  it("keeps every unchanged part as the object the store has", () => {
    const next = structuredClone(current);
    next.ms = 20;
    next.bounds[1].x = 3;
    const kept = keepShared(current, next);
    expect(kept).toEqual(next);
    expect(kept).not.toBe(current);
    expect(kept.overlay).toBe(current.overlay);
    expect(kept.bounds[0]).toBe(current.bounds[0]);
    expect(kept.bounds[1]).not.toBe(current.bounds[1]);
  });

  it("keeps the whole value when nothing changed", () => {
    expect(keepShared(current, structuredClone(current))).toBe(current);
  });

  it("takes values of another shape as they come", () => {
    expect(keepShared<unknown>(current, null)).toBeNull();
    expect(keepShared<unknown>(null, current)).toBe(current);
    expect(keepShared<unknown>([1, 2], { 0: 1 })).toEqual({ 0: 1 });
  });
});
