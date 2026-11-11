import { describe, expect, it } from "vitest";
import { type FieldState, fieldReducer, IDLE } from "./usePanelEdit";

describe("the field state machine", () => {
  const typed: FieldState = fieldReducer(IDLE, { type: "type", text: "300" });

  it("keeps the author's text while editing", () => {
    // Server updates do not reach the reducer: the field shows `text` whenever it is set.
    expect(typed.text).toBe("300");
  });

  it("restores the current value on Escape", () => {
    expect(fieldReducer(typed, { type: "escape" })).toEqual(IDLE);
  });

  it("returns to the server's value once its change is applied", () => {
    const sent = fieldReducer(typed, { type: "commit", request: 4 });
    expect(sent.text).toBe("300");
    expect(fieldReducer(sent, { type: "outcome", request: 4, outcome: { status: "applied" } })).toEqual(IDLE);
  });

  it("keeps the text and shows the console's message when refused", () => {
    const sent = fieldReducer(typed, { type: "commit", request: 5 });
    const refused = fieldReducer(sent, {
      type: "outcome",
      request: 5,
      outcome: { status: "error", text: "ValueError: rect1.w: expected a positive number, got -5" },
    });
    expect(refused).toEqual({
      text: "300",
      request: null,
      error: "ValueError: rect1.w: expected a positive number, got -5",
    });
  });

  it("clears the error when the text changes", () => {
    const refused: FieldState = { text: "-5", request: null, error: "bad" };
    expect(fieldReducer(refused, { type: "type", text: "5" }).error).toBeNull();
  });

  it("ignores outcomes of other requests", () => {
    const sent = fieldReducer(typed, { type: "commit", request: 6 });
    expect(fieldReducer(sent, { type: "outcome", request: 9, outcome: { status: "applied" } })).toBe(sent);
  });
});
