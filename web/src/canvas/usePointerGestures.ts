import { type MouseEvent, type PointerEvent, useCallback, useEffect, useRef } from "react";
import { send } from "../connection/client";
import { useEditor } from "../connection/store";
import { promptControl } from "../console/promptControl";
import { toSlide } from "./geometry";
import { createMoveBatcher } from "./moveBatcher";

/** Moves go out once per frame; everything else first sends the pending move (FR-007). */
const pointer = createMoveBatcher(send);

/** Sends pointer gestures on the slide to the server in slide coordinates. */
export function usePointerGestures() {
  const dragging = useRef(false);
  // The last move sent while dragging, so pressing or releasing Shift updates the axis lock
  // without moving the pointer.
  const lastMove = useRef<{ x: number; y: number; snap: boolean; alt: boolean } | null>(null);

  const position = (event: MouseEvent<HTMLElement>) => {
    const box = event.currentTarget.getBoundingClientRect();
    return toSlide(
      event.clientX - box.left,
      event.clientY - box.top,
      box.width,
      useEditor.getState().resolution,
    );
  };

  const onPointerDown = useCallback((event: PointerEvent<HTMLElement>) => {
    if (event.button !== 0) return;
    // While a field picks an element, a click picks it. With the console prompt
    // focused, Ctrl+click inserts the element's name; a plain click selects as usual and takes
    // focus out of the prompt (feature 018).
    if (useEditor.getState().pick) {
      pointer.send({ type: "hit_test", ...position(event) });
      return;
    }
    if (promptControl.focused()) {
      if (event.ctrlKey) {
        pointer.send({ type: "hit_test", ...position(event) });
        return;
      }
      promptControl.blur();
    }
    event.currentTarget.setPointerCapture(event.pointerId);
    dragging.current = true;
    pointer.send({
      type: "pointer_down",
      ...position(event),
      tool: useEditor.getState().tool,
      extend: event.shiftKey || event.ctrlKey || event.metaKey,
      snap: event.ctrlKey,
      alt: event.altKey,
      image: useEditor.getState().chosenImage,
      tool_session: useEditor.getState().toolSession,
    });
  }, []);

  const onPointerMove = useCallback((event: PointerEvent<HTMLElement>) => {
    // The pen previews its next segment without a press, and the node tool shows what a press
    // would grab (feature 012).
    const { tool, nodeEdit } = useEditor.getState();
    if (dragging.current || tool === "pen" || (tool === "node" && nodeEdit)) {
      const at = position(event);
      if (dragging.current) lastMove.current = { ...at, snap: event.ctrlKey, alt: event.altKey };
      pointer.move({
        type: "pointer_move",
        ...at,
        snap: event.ctrlKey,
        constrain: event.shiftKey,
        // Alt makes a selection box take only what it encloses (feature 015).
        alt: event.altKey,
      });
    }
  }, []);

  const onPointerUp = useCallback((event: PointerEvent<HTMLElement>) => {
    if (!dragging.current) return;
    dragging.current = false;
    lastMove.current = null;
    const tool = useEditor.getState().tool;
    if (tool === "text" || tool === "code" || tool === "math") useEditor.setState({ markupOpening: true });
    pointer.send({
      type: "pointer_up",
      ...position(event),
      snap: event.ctrlKey,
      constrain: event.shiftKey,
      alt: event.altKey,
    });
  }, []);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape" && dragging.current) {
        dragging.current = false;
        lastMove.current = null;
        pointer.send({ type: "cancel_gesture" });
      }
    };
    // Shift pressed or released mid-drag turns the axis lock on or off at once (R-03).
    const onShift = (event: KeyboardEvent) => {
      const last = lastMove.current;
      if (event.key !== "Shift" || event.repeat || !dragging.current || !last) return;
      pointer.move({ type: "pointer_move", ...last, constrain: event.type === "keydown" });
    };
    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("keydown", onShift);
    window.addEventListener("keyup", onShift);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("keydown", onShift);
      window.removeEventListener("keyup", onShift);
    };
  }, []);

  // Keeps keyboard focus in the prompt when Ctrl+clicking to insert a name.
  const onMouseDown = useCallback((event: MouseEvent<HTMLElement>) => {
    if ((event.ctrlKey && promptControl.focused()) || useEditor.getState().pick)
      event.preventDefault();
  }, []);

  const onDoubleClick = useCallback((event: MouseEvent<HTMLElement>) => {
    if (!promptControl.active()) pointer.send({ type: "open_editor_at", ...position(event) });
  }, []);

  return { onPointerDown, onPointerMove, onPointerUp, onMouseDown, onDoubleClick };
}
