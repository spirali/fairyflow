import { useEffect } from "react";
import { send } from "../connection/client";
import { useEditor } from "../connection/store";
import { addScene, duplicateScene } from "../scenes/commands";
import { timelineKey } from "../timeline/useTimelineKeys";
import { renameRegistry } from "./renameRegistry";

function isTyping(target: EventTarget | null): boolean {
  return (
    target instanceof HTMLElement &&
    (target.tagName === "INPUT" || target.tagName === "TEXTAREA" || target.isContentEditable)
  );
}

function deleteFocused(): void {
  const { focusArea, currentScene } = useEditor.getState();
  if (focusArea === "scenes") send({ type: "delete_scene", id: currentScene });
  else send({ type: "delete_selection" });
}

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

/** One dispatcher for all shortcuts. Actions depend on the focused area. */
export function useShortcuts(): void {
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (isTyping(event.target)) return;
      const control = event.ctrlKey || event.metaKey;
      const key = event.key.toLowerCase();
      const editor = useEditor.getState();
      let handled = true;

      if (control && key === "z") send({ type: event.shiftKey ? "redo" : "undo" });
      else if (control && key === "n") addScene();
      else if (control && event.shiftKey && key === "d") duplicateScene(editor.currentScene, true);
      else if (control && key === "d") duplicateScene(editor.currentScene);
      else if (event.altKey && key === "arrowup" && editor.focusArea === "scenes")
        moveCurrentScene(-1);
      else if (event.altKey && key === "arrowdown" && editor.focusArea === "scenes")
        moveCurrentScene(1);
      else if (control || event.altKey) handled = false;
      else if (key === "v") editor.setTool("select");
      else if (key === "r") editor.setTool("rect");
      else if (key === "delete") deleteFocused();
      else if (key === "f2") startRename();
      else handled = timelineKey(event);

      if (handled) event.preventDefault();
    };
    // Capture phase, ahead of the list widgets' own key handling.
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, []);
}
