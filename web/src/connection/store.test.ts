import { beforeEach, describe, expect, it, vi } from "vitest";

const sent: unknown[] = [];
vi.mock("./client", () => ({ send: (message: unknown) => sent.push(message) }));

const { useEditor } = await import("./store");

function finished(tool: string, session = useEditor.getState().toolSession) {
  // What the client does on `tool_finished` (client.ts).
  const editor = useEditor.getState();
  if (editor.tool === tool && editor.toolSession === session && !editor.toolLocked) {
    editor.setTool("select");
  }
}

describe("tool locking (FR-003a, R-02)", () => {
  beforeEach(() => {
    sent.length = 0;
    useEditor.setState({ tool: "select", toolLocked: false, chosenImage: null });
  });

  it("locks when the active tool's key is pressed again", () => {
    useEditor.getState().setTool("rect");
    expect(useEditor.getState().toolLocked).toBe(false);
    useEditor.getState().setTool("rect");
    expect(useEditor.getState()).toMatchObject({ tool: "rect", toolLocked: true });
  });

  it("locks on Shift-click", () => {
    useEditor.getState().setTool("ellipse", { lock: true });
    expect(useEditor.getState()).toMatchObject({ tool: "ellipse", toolLocked: true });
  });

  it("unlocks on select, Escape or another tool", () => {
    for (const next of ["select", "line"] as const) {
      useEditor.getState().setTool("rect", { lock: true });
      useEditor.getState().setTool(next);
      expect(useEditor.getState()).toMatchObject({ tool: next, toolLocked: false });
    }
  });

  it("returns to select after an element unless locked", () => {
    useEditor.getState().setTool("rect");
    finished("rect");
    expect(useEditor.getState().tool).toBe("select");
    useEditor.getState().setTool("rect", { lock: true });
    finished("rect");
    expect(useEditor.getState().tool).toBe("rect");
  });

  it("ignores a finished tool that is no longer active", () => {
    useEditor.getState().setTool("pen");
    useEditor.getState().setTool("rect");
    finished("pen");
    expect(useEditor.getState().tool).toBe("rect");
    expect(sent).toContainEqual({ type: "pen_finish", close: false });
  });

  it("ignores a late answer once the same tool was chosen again", () => {
    useEditor.getState().setTool("text");
    const session = useEditor.getState().toolSession;
    useEditor.getState().setTool("select");
    useEditor.getState().setTool("text");
    finished("text", session);
    expect(useEditor.getState().tool).toBe("text");
  });

  it("never locks select", () => {
    useEditor.getState().setTool("select");
    useEditor.getState().setTool("select");
    expect(useEditor.getState().toolLocked).toBe(false);
  });

  it("asks for a file when the image tool is chosen, and keeps it while locked", () => {
    useEditor.getState().setTool("image");
    expect(useEditor.getState().imageDialogOpen).toBe(true);
    useEditor.setState({ chosenImage: "assets/a.png", imageDialogOpen: false });
    useEditor.getState().setTool("image");
    expect(useEditor.getState()).toMatchObject({
      toolLocked: true,
      chosenImage: "assets/a.png",
      imageDialogOpen: false,
    });
  });
});
