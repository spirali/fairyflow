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

describe("the copy and reorder actions (feature 016)", async () => {
  const sent: unknown[] = [];
  vi.resetModules();
  vi.doMock("../connection/client", () => ({ send: (message: unknown) => sent.push(message) }));
  const { registerCopyActions } = await import("./copyActions");
  const { useEditor } = await import("../connection/store");
  const registry = await import("./actions");
  registerCopyActions(useEditor.getState);

  it("registers every action under its console name", () => {
    const names = registry.actions().map((a) => a.consoleName);
    for (const name of [
      "duplicate()",
      "copy()",
      "cut()",
      "paste()",
      "send_forward()",
      "send_backward()",
      "send_to_front()",
      "send_to_back()",
    ]) {
      expect(names).toContain(name);
    }
  });

  it("needs a selection, except paste", () => {
    useEditor.setState({ selection: [] });
    expect(registry.runAction("duplicate")).toBe("Select one or more elements.");
    expect(registry.runAction("send_to_front")).toBe("Select one or more elements.");
    expect(registry.runAction("paste")).toBe(true);
    expect(sent).toEqual([{ type: "paste" }]);
  });

  it("sends the matching message", () => {
    sent.length = 0;
    useEditor.setState({ selection: ["rect1"] });
    registry.runAction("duplicate");
    registry.runAction("cut");
    registry.runAction("send_backward");
    registry.runAction("send_to_front");
    expect(sent).toEqual([
      { type: "duplicate_selection" },
      { type: "cut_selection" },
      { type: "reorder_selection", step: "backward" },
      { type: "reorder_selection", step: "front" },
    ]);
  });
});

describe("the style actions (feature 028)", async () => {
  const sent: unknown[] = [];
  vi.resetModules();
  vi.doMock("../connection/client", () => ({ send: (message: unknown) => sent.push(message) }));
  const { registerStyleActions } = await import("../properties/styleCommands");
  const { useEditor } = await import("../connection/store");
  const registry = await import("./actions");
  registerStyleActions();

  const select = (set: string[], overrides = set.length > 0) => {
    const rows = ["fill", "stroke_width"].map((member) => ({
      member,
      parts: [],
      styled: true,
      source: set.includes(member) ? "static" : "inherited",
    }));
    const panel = { single: { id: "rect1", rows }, multi: null, read_only: false, style: { name: "shape", overrides } };
    useEditor.setState({ panel: panel as never });
  };

  it("are named as the console calls", () => {
    expect(registry.actions().map((a) => a.consoleName)).toEqual([
      "project.styles.from_element()",
      "update_from()",
      "inherit()",
      "inherit(member)",
    ]);
  });

  it("need a selection with a style, and say why not", () => {
    useEditor.setState({ panel: null });
    expect(registry.runAction("style.new")).toBe("Select shapes, paths, text or code.");
    select([]);
    expect(registry.runAction("style.update")).toContain("Nothing is set");
    expect(registry.runAction("style.reset")).toContain("Nothing is set");
    select(["fill", "stroke_width"]);
    expect(registry.runAction("style.reset")).toContain("Several properties");
  });

  it("send the panel's changes", () => {
    sent.length = 0;
    select(["stroke_width"]);
    registry.runAction("style.reset");
    registry.runAction("style.reset_all");
    expect(sent.map((m) => (m as { change: unknown }).change)).toEqual([
      { type: "inherit", member: "stroke_width" },
      { type: "inherit", member: null },
    ]);
  });
});
