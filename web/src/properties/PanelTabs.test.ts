import { describe, expect, it } from "vitest";
import { pickTab } from "./PanelTabs";

// Feature 012, FR-012 and FR-013.
describe("pickTab", () => {
  const text = ["text", "position", "style", "lifetime"] as const;
  const rect = ["position", "style", "lifetime"] as const;
  const image = ["position", "image", "lifetime"] as const;
  const component = ["parameters", "position", "lifetime"] as const;

  it("opens a text on its Text tab when the open tab does not apply", () => {
    expect(pickTab("image", text)).toBe("text");
    expect(pickTab(null, text)).toBe("text");
  });

  it("opens a component on its Parameters tab when the open tab does not apply", () => {
    expect(pickTab("style", component)).toBe("parameters");
    expect(pickTab(null, component)).toBe("parameters");
  });

  it("keeps the open tab when the next selection has it", () => {
    expect(pickTab("lifetime", text)).toBe("lifetime");
    expect(pickTab("lifetime", component)).toBe("lifetime");
    expect(pickTab("position", text)).toBe("position");
    expect(pickTab("style", rect)).toBe("style");
    expect(pickTab("lifetime", image)).toBe("lifetime");
  });

  it("falls back to the first tab", () => {
    expect(pickTab("text", rect)).toBe("position");
    expect(pickTab(null, rect)).toBe("position");
    expect(pickTab("style", [])).toBeNull();
  });
});
