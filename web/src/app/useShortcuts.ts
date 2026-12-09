import { useEffect } from "react";
import { send } from "../connection/client";
import type { ReorderStep } from "../connection/generated/ReorderStep";
import type { Tool } from "../connection/generated/Tool";
import { useEditor } from "../connection/store";
import { addScene, duplicateScene } from "../scenes/commands";
import { timelineKey } from "../timeline/useTimelineKeys";
import { renameRegistry } from "./renameRegistry";

function isTyping(target: EventTarget | null): boolean {
  return (
    target instanceof HTMLElement &&
    (target.tagName === "INPUT" ||
      target.tagName === "TEXTAREA" ||
      target.tagName === "SELECT" ||
      target.isContentEditable)
  );
}

/** Whether the canvas or the element tree has the focus, where copy and reorder keys apply. */
function onElements(): boolean {
  const { focusArea } = useEditor.getState();
  return focusArea === "canvas" || focusArea === "tree";
}

/** Ctrl+D: duplicates the selected elements, or the scene when the scene list has the focus or
 * nothing is selected (feature 016, FR-010). */
function duplicateFocused(): void {
  const { selection, currentScene } = useEditor.getState();
  if (onElements() && selection.length > 0) send({ type: "duplicate_selection" });
  else duplicateScene(currentScene);
}

function deleteFocused(): void {
  const { focusArea, currentScene, nodeEdit, keySelection } = useEditor.getState();
  if (focusArea === "timeline" && keySelection.length > 0) send({ type: "key_delete", picks: keySelection });
  else if (focusArea === "scenes") send({ type: "delete_scene", id: currentScene });
  else if (nodeEdit) send({ type: "node_command", command: "delete" });
  else send({ type: "delete_selection" });
}

/** Enter: finish the pen's path, or switch to the node tool for the selected path (FR-009). */
function enterKey(): boolean {
  const { tool, selection, nodeEdit, setTool } = useEditor.getState();
  if (tool === "pen") {
    send({ type: "pen_finish", close: false });
    return true;
  }
  if (!nodeEdit && selection.length === 1) {
    // A text, code or math element opens in the Text tab; any other element with nodes, the
    // node tool.
    const kind = useEditor.getState().panel?.single?.kind;
    if (kind === "text" || kind === "code" || kind === "math") send({ type: "open_editor", id: selection[0] });
    else setTool("node");
    return true;
  }
  return false;
}

/** Escape: finish the pen's path, leave node editing, or go back to select (FR-008). */
function escapeKey(): boolean {
  const { tool, nodeEdit, setTool, markup, markupOpening } = useEditor.getState();
  if (markup?.pending || markupOpening) {
    // Before the new element's editor has focus: the same as Escape inside it.
    send({ type: "editor_commit" });
    useEditor.setState({ markup: null, markupProblem: null, markupOpening: false });
    setTool("select");
    return true;
  }
  if (tool === "pen") {
    send({ type: "pen_finish", close: false });
    setTool("select");
    return true;
  }
  if (tool === "node") {
    // Back to select, keeping the selection (research R-06).
    setTool("select");
    return true;
  }
  if (nodeEdit) {
    send({ type: "node_edit", id: null });
    return true;
  }
  if (tool !== "select") {
    setTool("select");
    return true;
  }
  // The selected slide is deselected (feature 036).
  if (useEditor.getState().slideSelected) {
    send({ type: "select", ids: [] });
    return true;
  }
  return false;
}

/** Whether Ctrl+C or Ctrl+X should copy the text the author selected on the page instead. */
function hasTextSelection(): boolean {
  return (window.getSelection()?.toString() ?? "") !== "";
}

/** Ctrl+[ and Ctrl+] move the selection in painting order. The physical key is matched, so they
 * work on layouts where the brackets need AltGr, and Shift does not turn them into braces. */
function reorderStep(event: KeyboardEvent): ReorderStep | null {
  if (event.code === "BracketRight") return event.shiftKey ? "front" : "forward";
  if (event.code === "BracketLeft") return event.shiftKey ? "back" : "backward";
  return null;
}

const TOOL_KEYS: Record<string, Tool> = {
  v: "select",
  n: "node",
  r: "rect",
  e: "ellipse",
  l: "line",
  a: "arrow",
  p: "pen",
  t: "text",
  c: "code",
  m: "math",
  i: "image",
};

function moveCurrentScene(step: number): void {
  const { scenes, currentScene } = useEditor.getState();
  const index = scenes.findIndex((s) => s.id === currentScene);
  const target = index + step;
  if (index >= 0 && target >= 0 && target < scenes.length) {
    send({ type: "move_scene", id: currentScene, index: target });
  }
}

function startRename(): void {
  const { focusArea, currentScene, selection } = useEditor.getState();
  if (focusArea === "scenes") renameRegistry.scene(currentScene);
  else if (focusArea === "tree" && selection[0]) renameRegistry.element(selection[0]);
}

/** Handles a key pressed outside text fields, for the focused area. Returns whether it did.
 * `docs/shortcuts.md` documents these keys; `shortcutsDoc.test.ts` checks that it lists every
 * one, and nothing this does not handle. */
export function handleShortcut(event: KeyboardEvent): boolean {
  // While disconnected, shortcuts do nothing; the overlay explains why (FR-027).
  if (useEditor.getState().connection !== "open") return false;
  if (isTyping(event.target)) return false;
  const control = event.ctrlKey || event.metaKey;
  const key = event.key.toLowerCase();
  const editor = useEditor.getState();
  let handled = true;

  if (control && key === "z") send({ type: event.shiftKey ? "redo" : "undo" });
  else if (control && key === "n") addScene();
  else if (control && event.shiftKey && key === "d") duplicateScene(editor.currentScene, true);
  else if (control && key === "d") duplicateFocused();
  else if (control && !event.altKey && reorderStep(event) && onElements()) {
    send({ type: "reorder_selection", step: reorderStep(event) as ReorderStep });
  } else if (
    control &&
    !event.altKey &&
    (key === "c" || key === "x" || key === "v") &&
    onElements() &&
    !(key !== "v" && hasTextSelection())
  ) {
    if (key === "c") send({ type: "copy_selection" });
    else if (key === "x") send({ type: "cut_selection" });
    else send({ type: "paste" });
  }
  else if (event.altKey && key === "arrowup" && editor.focusArea === "scenes")
    moveCurrentScene(-1);
  else if (event.altKey && key === "arrowdown" && editor.focusArea === "scenes")
    moveCurrentScene(1);
  else if (control && key === "k") useEditor.setState({ paletteOpen: true });
  else if (control && key === "g") useEditor.setState({ groupMenuOpen: true });
  else if (control || event.altKey) handled = false;
  else if (key in TOOL_KEYS && !event.shiftKey) editor.setTool(TOOL_KEYS[key]);
  else if (key === "z" && !event.shiftKey)
    send({ type: "set_view_mode", mode: editor.viewMode === "flat" ? "as_played" : "flat" });
  else if (key === "s" && editor.nodeEdit)
    send({ type: "node_command", command: "toggle_smooth" });
  else if (key === "enter" && enterKey()) handled = true;
  else if (key === "escape" && escapeKey()) handled = true;
  else if (key === "delete" || (key === "backspace" && editor.focusArea === "timeline")) deleteFocused();
  else if (key === "f2") startRename();
  else handled = timelineKey(event);
  return handled;
}

/** One dispatcher for all shortcuts. Actions depend on the focused area. */
export function useShortcuts(): void {
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (handleShortcut(event)) event.preventDefault();
    };
    // Capture phase, ahead of the list widgets' own key handling.
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, []);
}
