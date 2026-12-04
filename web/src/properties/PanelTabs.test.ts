import { describe, expect, it } from "vitest";
import { pickTab } from "./PanelTabs";

// Feature 012, FR-012 and FR-013.
describe("pickTab", () => {
  const text = ["text", "position", "style", "lifetime"] as const;
  const rect = ["position", "style", "lifetime"] as const;

  it("opens a text on its Text tab", () => {
    expect(pickTab("lifetime", rect, text)).toBe("text");
    expect(pickTab(null, [], text)).toBe("text");
  });

  it("opens a component on its Parameters tab, and keeps the open tab between components", () => {
    const component = ["parameters", "position", "lifetime"] as const;
    expect(pickTab("style", rect, component)).toBe("parameters");
    expect(pickTab(null, [], component)).toBe("parameters");
    expect(pickTab("position", component, component)).toBe("position");
  });

  it("keeps the open tab from one text to another", () => {
    expect(pickTab("lifetime", text, text)).toBe("lifetime");
  });

  it("keeps the open tab when the next selection has it", () => {
    expect(pickTab("style", text, rect)).toBe("style");
  });

  it("falls back to the first tab", () => {
    expect(pickTab("text", text, rect)).toBe("position");
    expect(pickTab(null, [], rect)).toBe("position");
    expect(pickTab("style", rect, [])).toBeNull();
  });
});
