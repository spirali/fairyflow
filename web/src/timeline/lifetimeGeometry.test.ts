import { describe, expect, it } from "vitest";
import type { LifetimeView } from "../connection/generated/LifetimeView";
import {
  barGeometry,
  clampSpan,
  edgeDirection,
  lifetimeText,
  segmentAt,
  spanOf,
  tapers,
  toMessage,
} from "./lifetimeGeometry";

const segments = Array.from({ length: 6 }, (_, index) => ({ index, cue: null }));
const view = (over: Partial<LifetimeView> = {}): LifetimeView => ({
  born: null,
  dies: null,
  fade_in: { type: "none" },
  fade_out: { type: "none" },
  wipe_in: { kind: "none", direction: null, seconds: null },
  wipe_out: { kind: "none", direction: null, seconds: null },
  segments,
  playhead_segment: 0,
  ...over,
});

describe("segmentAt", () => {
  it("finds the thumbnail under the pointer, counting from the window's first", () => {
    expect(segmentAt(100, 100, 0, 6)).toBe(0);
    expect(segmentAt(177, 100, 0, 6)).toBe(0); // the gap after it
    expect(segmentAt(178, 100, 0, 6)).toBe(1);
    expect(segmentAt(178, 100, 3, 6)).toBe(4);
  });
  it("stays inside the scene", () => {
    expect(segmentAt(0, 100, 0, 6)).toBe(0);
    expect(segmentAt(5000, 100, 3, 6)).toBe(5);
  });
});

describe("edgeDirection", () => {
  it("scrolls within 24 px of an edge, or past it", () => {
    expect(edgeDirection(123, 100, 600)).toBe(-1);
    expect(edgeDirection(20, 100, 600)).toBe(-1);
    expect(edgeDirection(124, 100, 600)).toBe(0);
    expect(edgeDirection(576, 100, 600)).toBe(0);
    expect(edgeDirection(577, 100, 600)).toBe(1);
    expect(edgeDirection(900, 100, 600)).toBe(1);
  });
});

describe("a span", () => {
  it("runs to the scene's ends where unset", () => {
    expect(spanOf(view())).toEqual({ from: 0, to: 5 });
    expect(spanOf(view({ born: segments[2], dies: segments[3] }))).toEqual({ from: 2, to: 3 });
  });
  it("never inverts: the dragged end stops at the other", () => {
    expect(clampSpan("born", 5, { from: 1, to: 3 })).toEqual({ from: 3, to: 3 });
    expect(clampSpan("dies", 0, { from: 1, to: 3 })).toEqual({ from: 1, to: 1 });
    expect(clampSpan("dies", 5, { from: 1, to: 3 })).toEqual({ from: 1, to: 5 });
  });
  it("leaves the scene's ends unset in the message", () => {
    expect(toMessage({ from: 0, to: 5 }, 6)).toEqual({ from: null, to: null });
    expect(toMessage({ from: 1, to: 4 }, 6)).toEqual({ from: 1, to: 4 });
  });
});

describe("barGeometry", () => {
  it("spans the thumbnails of the first to the last segment", () => {
    expect(barGeometry({ from: 1, to: 3 }, 0, 5)).toEqual({
      left: 78,
      right: 306,
      continues: { left: false, right: false },
    });
  });
  it("runs to the window's edge where the span goes on", () => {
    expect(barGeometry({ from: 1, to: 9 }, 2, 5)).toEqual({
      left: 0,
      right: 384,
      continues: { left: true, right: true },
    });
  });
  it("has no width when wholly out of view", () => {
    expect(barGeometry({ from: 0, to: 1 }, 4, 3)).toEqual({
      left: 0,
      right: 0,
      continues: { left: true, right: false },
    });
    expect(barGeometry({ from: 8, to: 9 }, 0, 3)).toEqual({
      left: 228,
      right: 228,
      continues: { left: false, right: true },
    });
  });
});

describe("lifetimeText", () => {
  it("names the segments and fades", () => {
    const faded = view({
      born: segments[1],
      dies: segments[3],
      fade_in: { type: "seconds", value: 0.3 },
    });
    expect(lifetimeText(faded)).toBe("born seg 2 · dies end of seg 4 · fade in 0.3s · out none");
  });
  it("adds the wipes when there are any", () => {
    const wiped = view({ wipe_in: { kind: "wipe", direction: "right", seconds: 0.3 } });
    expect(lifetimeText(wiped)).toBe(
      "from the start · to the end · fade in none · out none · wipe in right 0.3s · out none",
    );
    expect(tapers(wiped, "in")).toBe(true);
    expect(tapers(wiped, "out")).toBe(false);
  });
  it("names the scene's ends and custom fades", () => {
    const whole = view({ dies: segments[5], fade_out: { type: "custom" } });
    expect(lifetimeText(whole)).toBe("from the start · to the end · fade in none · out custom");
  });
});
