import { describe, expect, it } from "vitest";
import type { TreeRow } from "../connection/generated/TreeRow";
import { shortestReference } from "./reference";

const row = (id: string, name: string | null, children: TreeRow[] = []): TreeRow =>
  ({ id, name, kind: "rect", children, born: null, dies: null, alive: true, file: null }) as unknown as TreeRow;

describe("shortestReference", () => {
  const tree = [
    row("group1", "card", [row("rect1", "rect1"), row("rect2", "title")]),
    row("group2", "card_2", [row("rect3", "rect1")]),
    row("rect4", "solo"),
  ];
  it("uses the bare name when it is unique", () => {
    expect(shortestReference(tree, "rect2")).toBe("title");
    expect(shortestReference(tree, "rect4")).toBe("solo");
  });
  it("uses the path when the name is ambiguous", () => {
    expect(shortestReference(tree, "rect1")).toBe("card.rect1");
    expect(shortestReference(tree, "rect3")).toBe("card_2.rect1");
  });
  it("uses the ID of an element nobody named", () => {
    const unnamed = [row("rect5", null), row("rect6", "rect5")];
    expect(shortestReference(unnamed, "rect5")).toBe("rect5");
    expect(shortestReference(unnamed, "rect6")).toBe("rect5");
  });
});
