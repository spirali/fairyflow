import { describe, expect, it } from "vitest";
import { layoutEnabled } from "./layoutActions";
import type { EditorState } from "../connection/store";

const state = (panel: unknown) => ({ panel }) as unknown as EditorState;

describe("layoutEnabled", () => {
  it("offers every action until the server has said otherwise", () => {
    expect(layoutEnabled(state(null), "group")).toBe(true);
    // A panel from a server that sends no list yet.
    expect(layoutEnabled(state({ single: null, multi: null }), "group")).toBe(true);
  });

  it("gives the reason of a refused action", () => {
    const panel = { layout_actions: [{ id: "group", enabled: false, reason: "nothing selected" }] };
    expect(layoutEnabled(state(panel), "group")).toBe("nothing selected");
    expect(layoutEnabled(state(panel), "expand")).toBe(true);
  });
});
