import { describe, expect, it } from "vitest";
import { EMPTY_SEGMENT_MS, fit, follow, pan, rulerStep, zoom } from "./timelineView";

describe("timelineView", () => {
  it("fits the segment, and shows 2 s of an empty one", () => {
    expect(fit(20000)).toEqual({ fromMs: 0, toMs: 20000, fitted: true });
    expect(fit(0).toMs).toBe(EMPTY_SEGMENT_MS);
  });

  it("zooms about the pointer, keeping the time under it fixed", () => {
    const view = zoom(fit(20000), 5000, 4, 20000);
    expect(view.toMs - view.fromMs).toBe(5000);
    // 5 s was a quarter of the way across; it still is.
    expect((5000 - view.fromMs) / (view.toMs - view.fromMs)).toBeCloseTo(0.25);
    expect(view.fitted).toBe(false);
  });

  it("pans within the segment", () => {
    const view = zoom(fit(20000), 0, 4, 20000);
    expect(pan(view, -3000, 20000).fromMs).toBe(0);
    expect(pan(view, 100000, 20000).toMs).toBe(20000);
  });

  it("zooming out past the segment fits it again", () => {
    const view = zoom(zoom(fit(20000), 0, 4, 20000), 0, 0.1, 20000);
    expect(view).toEqual({ fromMs: 0, toMs: 20000, fitted: true });
  });

  it("follows the playhead when it leaves the view", () => {
    const view = zoom(fit(20000), 0, 4, 20000);
    expect(follow(view, 4000, 20000)).toBe(view);
    expect(follow(view, 6000, 20000).fromMs).toBe(6000);
  });

  it("labels whole seconds, then half seconds, then frames", () => {
    expect(rulerStep(fit(10000), 600)).toBe(1000);
    expect(rulerStep({ fromMs: 0, toMs: 4000, fitted: false }, 600)).toBe(500);
    expect(rulerStep({ fromMs: 0, toMs: 200, fitted: false }, 600)).toBeCloseTo(1000 / 30);
    expect(rulerStep(fit(120000), 600)).toBe(30000);
  });
});
