import { describe, expect, it, vi } from "vitest";

const sent: unknown[] = [];
vi.mock("../connection/client", () => ({ send: (message: unknown) => sent.push(message) }));

const { actions, runAction } = await import("./actions");
const { registerActions } = await import("./registerActions");
const { useEditor } = await import("../connection/store");

describe("the unbind action (feature 017)", () => {
  registerActions();
  const row = (member: string, bound: boolean) =>
    ({
      member,
      binding: bound ? { key: member, text: "title.y + 50", error: null } : null,
    }) as never;

  it("has the console's name", () => {
    expect(actions().find((a) => a.id === "unbind")?.consoleName).toBe("unbind()");
  });

  it("is refused where nothing is bound and unbinds each bound row otherwise", () => {
    useEditor.setState({ panel: { single: { id: "rect2", rows: [row("x", false)] } } as never });
    expect(runAction("unbind")).toBe("Nothing here is bound to an expression.");
    useEditor.setState({
      panel: { single: { id: "rect2", rows: [row("x", false), row("y", true), row("w", true)] } } as never,
    });
    expect(runAction("unbind")).toBe(true);
    const changes = sent
      .filter((m): m is { type: string; change: { member: string } } => (m as { type: string }).type === "panel_edit")
      .map((m) => m.change.member);
    expect(changes).toEqual(["y", "w"]);
  });
});
