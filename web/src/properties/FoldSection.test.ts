import { describe, expect, it } from "vitest";
import { foldKey, foldOpen, toggledFolds } from "./FoldSection";

// Feature 036: the Zoom section's fold.
describe("fold sections", () => {
  const key = foldKey("group1", "zoom");

  it("starts as the server says", () => {
    expect(foldOpen({}, key, false)).toBe(false);
    expect(foldOpen({}, key, true)).toBe(true);
  });

  it("remembers a toggle over the default", () => {
    const opened = toggledFolds({}, key, false);
    expect(foldOpen(opened, key, false)).toBe(true);
    expect(foldOpen(opened, key, true)).toBe(true);
    const closed = toggledFolds(opened, key, true);
    expect(foldOpen(closed, key, true)).toBe(false);
  });

  it("keeps each element's fold apart", () => {
    const folds = toggledFolds({}, key, false);
    expect(foldOpen(folds, foldKey("group2", "zoom"), false)).toBe(false);
  });
});
