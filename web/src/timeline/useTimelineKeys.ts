import { send } from "../connection/client";
import { useEditor } from "../connection/store";

/** Handles a key belonging to the timeline. Returns whether it did. */
export function timelineKey(event: KeyboardEvent): boolean {
  const { currentSegment, segments, selection } = useEditor.getState();
  const goSegment = (index: number) => {
    if (index >= 0 && index < segments.length) send({ type: "go_segment", index });
  };
  switch (event.key) {
    case " ":
      send({ type: "play" });
      return true;
    case "ArrowRight":
      send({ type: "next" });
      return true;
    case "ArrowLeft":
      send({ type: "back" });
      return true;
    case "PageUp":
      goSegment(currentSegment - 1);
      return true;
    case "PageDown":
      goSegment(currentSegment + 1);
      return true;
    case "Home":
      send({ type: "go_edge", end: false });
      return true;
    case "End":
      send({ type: "go_edge", end: true });
      return true;
    case "[":
      send({ type: "go_key", forward: false });
      return true;
    case "]":
      send({ type: "go_key", forward: true });
      return true;
    case ",":
      send({ type: "step_frames", count: event.shiftKey ? -10 : -1 });
      return true;
    case ".":
      send({ type: "step_frames", count: event.shiftKey ? 10 : 1 });
      return true;
    case "<":
      send({ type: "step_frames", count: -10 });
      return true;
    case ">":
      send({ type: "step_frames", count: 10 });
      return true;
    case "b":
    case "B":
      if (selection.length === 0) return false;
      send({ type: "born_here", fade: !event.shiftKey });
      return true;
    default:
      return false;
  }
}
