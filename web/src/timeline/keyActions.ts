import { ArrowsHorizontalIcon, BezierCurveIcon, HourglassMediumIcon, ScissorsIcon, TrashIcon } from "@phosphor-icons/react";
import { register } from "../app/actions";
import { send } from "../connection/client";
import { type EditorState, useEditor } from "../connection/store";

const picked = (state: EditorState): true | string =>
  state.keySelection.length > 0 ? true : "select keyframes in the timeline first";

const ONE_FRAME_MS = 1000 / 30;

function gesture(kind: "shift" | "stretch", amount: number): void {
  const { keySelection } = useEditor.getState();
  if (keySelection.length === 0) return;
  const about = Math.min(...keySelection.map((p) => p.at));
  send({ type: "key_gesture_begin", kind, picks: keySelection, about_ms: kind === "stretch" ? about : null });
  send({
    type: "key_gesture_update",
    by_ms: kind === "shift" ? amount : null,
    factor: kind === "stretch" ? amount : null,
  });
  send({ type: "key_gesture_end" });
}

/** Keyframe edits on the timeline's selection, under their console names (feature 013). */
export function registerKeyActions(): void {
  register({
    id: "time.insert",
    consoleName: "insert_time",
    label: "Wait: insert time at the playhead",
    icon: HourglassMediumIcon,
    enabled: () => true,
    run: () => send({ type: "insert_time", ms: Math.round(useEditor.getState().timeAmount * 1000) }),
  });
  register({
    id: "time.remove",
    consoleName: "remove_time",
    label: "Remove time from the playhead",
    icon: ScissorsIcon,
    enabled: () => true,
    run: () => send({ type: "remove_time", ms: Math.round(useEditor.getState().timeAmount * 1000) }),
  });
  register({
    id: "keys.clear",
    consoleName: "clear_keys",
    label: "Delete selected keyframes",
    icon: TrashIcon,
    shortcut: "Del",
    enabled: picked,
    run: () => send({ type: "key_delete", picks: useEditor.getState().keySelection }),
  });
  for (const [id, label, by] of [
    ["keys.shift_later", "Move selected keyframes 1 frame later", ONE_FRAME_MS],
    ["keys.shift_earlier", "Move selected keyframes 1 frame earlier", -ONE_FRAME_MS],
  ] as const) {
    register({ id, consoleName: "shift_keys", label, icon: ArrowsHorizontalIcon, enabled: picked, run: () => gesture("shift", by) });
  }
  for (const [id, label, factor] of [
    ["keys.stretch_double", "Stretch selected keyframes ×2", 2],
    ["keys.stretch_half", "Stretch selected keyframes ×0.5", 0.5],
  ] as const) {
    register({ id, consoleName: "stretch_keys", label, icon: ArrowsHorizontalIcon, enabled: picked, run: () => gesture("stretch", factor) });
  }
  for (const ease of ["linear", "ease-in", "ease-out", "ease-in-out", "step"]) {
    register({
      id: `keys.ease.${ease}`,
      consoleName: "ease_keys",
      label: `Ease selected keyframes: ${ease}`,
      icon: BezierCurveIcon,
      enabled: picked,
      run: () => send({ type: "key_ease", picks: useEditor.getState().keySelection, ease }),
    });
  }
}

export { gesture as keyGesture };
