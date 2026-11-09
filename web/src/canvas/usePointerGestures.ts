import { type PointerEvent, useCallback, useEffect, useRef } from "react";
import { send } from "../connection/client";
import { useEditor } from "../connection/store";
import { toSlide } from "./geometry";

/** Sends pointer gestures on the slide to the server in slide coordinates. */
export function usePointerGestures() {
  const dragging = useRef(false);

  const position = (event: PointerEvent<HTMLElement>) => {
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
    event.currentTarget.setPointerCapture(event.pointerId);
    dragging.current = true;
    send({
      type: "pointer_down",
      ...position(event),
      tool: useEditor.getState().tool,
      extend: event.shiftKey || event.ctrlKey || event.metaKey,
    });
  }, []);

  const onPointerMove = useCallback((event: PointerEvent<HTMLElement>) => {
    if (dragging.current) send({ type: "pointer_move", ...position(event) });
  }, []);

  const onPointerUp = useCallback((event: PointerEvent<HTMLElement>) => {
    if (!dragging.current) return;
    dragging.current = false;
    send({ type: "pointer_up", ...position(event) });
  }, []);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape" && dragging.current) {
        dragging.current = false;
        send({ type: "cancel_gesture" });
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  return { onPointerDown, onPointerMove, onPointerUp };
}
