import { describe, expect, it } from "vitest";
import { nextTick, programLabel, reloadedText, statusText } from "./fileStatusText";

describe("reload time", () => {
  const at = 1_000_000;
  it("counts seconds for the first minute", () => {
    expect(reloadedText(at, at)).toBe("↻ reloaded 0s ago");
    expect(reloadedText(at, at + 2_400)).toBe("↻ reloaded 2s ago");
    expect(nextTick(at, at + 2_400)).toBe(600);
  });
  it("counts minutes after that", () => {
    expect(reloadedText(at, at + 61_000)).toBe("↻ reloaded 1m ago");
    expect(nextTick(at, at + 61_000)).toBe(59_000);
  });
  it("is hidden after an hour", () => {
    expect(reloadedText(at, at + 3_600_000)).toBeNull();
    expect(nextTick(at, at + 3_600_000)).toBeNull();
  });
  it("is absent without a reload", () => {
    expect(reloadedText(null, at)).toBeNull();
  });
});

describe("status", () => {
  const row = { path: "assets/drawing1.kra", opened: true, reloaded_at_ms: null, problem: null };
  it("names the running program", () => {
    expect(statusText({ ...row, program: "krita" })).toBe("Editing in Krita");
    expect(programLabel("/snap/bin/inkscape")).toBe("Inkscape");
  });
  it("says nothing once it has closed", () => {
    expect(statusText({ ...row, program: null })).toBeNull();
  });
});
