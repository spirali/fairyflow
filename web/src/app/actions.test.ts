import { Fzf } from "fzf";
import { describe, expect, it, vi } from "vitest";

vi.mock("../connection/client", () => ({ send: () => {} }));

const { actions, register, runAction, searchText } = await import("./actions");
const { CursorIcon } = await import("@phosphor-icons/react");

describe("the action registry (R-14)", () => {
  const ran: string[] = [];
  register({
    id: "grid",
    consoleName: "grid()",
    label: "Arrange in grid…",
    icon: CursorIcon,
    enabled: () => true,
    run: () => ran.push("grid"),
  });
  register({
    id: "column",
    consoleName: "Column()",
    label: "Wrap in column",
    icon: CursorIcon,
    enabled: () => "Select two or more elements in the same parent.",
    run: () => ran.push("column"),
  });

  const find = (query: string) =>
    new Fzf(actions(), { selector: searchText }).find(query).map((r) => r.item.id);

  it("finds entries by console name and by label", () => {
    expect(find("grid")[0]).toBe("grid");
    expect(find("wrap col")[0]).toBe("column");
    expect(find("Column(")[0]).toBe("column");
  });

  it("keeps a disabled entry's reason and does not run it", () => {
    expect(runAction("column")).toBe("Select two or more elements in the same parent.");
    expect(ran).not.toContain("column");
  });

  it("runs an enabled entry", () => {
    expect(runAction("grid")).toBe(true);
    expect(ran).toContain("grid");
  });
});
