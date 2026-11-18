import {
  ArrowDownIcon,
  ArrowLineDownIcon,
  ArrowLineUpIcon,
  ArrowUpIcon,
  ClipboardTextIcon,
  CopyIcon,
  CopySimpleIcon,
  ScissorsIcon,
} from "@phosphor-icons/react";
import { send } from "../connection/client";
import type { ReorderStep } from "../connection/generated/ReorderStep";
import type { EditorState } from "../connection/store";
import { register } from "./actions";

const NOTHING_SELECTED = "Select one or more elements.";

function needsSelection(state: EditorState): true | string {
  return state.selection.length > 0 ? true : NOTHING_SELECTED;
}

/** Duplicate, copy, cut, paste and the four reorder actions, under their console names
 * (feature 016, contracts/ui-behavior.md). */
export function registerCopyActions(getState: () => EditorState): void {
  const message = (type: "duplicate_selection" | "copy_selection" | "cut_selection" | "paste") => () =>
    send({ type });
  register({
    id: "duplicate",
    consoleName: "duplicate()",
    label: "Duplicate",
    icon: CopySimpleIcon,
    shortcut: "Ctrl D",
    enabled: needsSelection,
    run: message("duplicate_selection"),
  });
  register({
    id: "copy",
    consoleName: "copy()",
    label: "Copy",
    icon: CopyIcon,
    shortcut: "Ctrl C",
    enabled: needsSelection,
    run: message("copy_selection"),
  });
  register({
    id: "cut",
    consoleName: "cut()",
    label: "Cut",
    icon: ScissorsIcon,
    shortcut: "Ctrl X",
    enabled: needsSelection,
    run: message("cut_selection"),
  });
  register({
    id: "paste",
    consoleName: "paste()",
    label: "Paste",
    icon: ClipboardTextIcon,
    shortcut: "Ctrl V",
    enabled: () => true,
    run: message("paste"),
  });
  const reorder = (
    id: string,
    consoleName: string,
    label: string,
    shortcut: string,
    icon: typeof ArrowUpIcon,
    step: ReorderStep,
  ) =>
    register({
      id,
      consoleName,
      label,
      icon,
      shortcut,
      enabled: (state) => (getState().selection.length > 0 ? true : needsSelection(state)),
      run: () => send({ type: "reorder_selection", step }),
    });
  reorder("send_forward", "send_forward()", "Send forward", "Ctrl ]", ArrowUpIcon, "forward");
  reorder("send_backward", "send_backward()", "Send backward", "Ctrl [", ArrowDownIcon, "backward");
  reorder("send_to_front", "send_to_front()", "Send to front", "Ctrl Shift ]", ArrowLineUpIcon, "front");
  reorder("send_to_back", "send_to_back()", "Send to back", "Ctrl Shift [", ArrowLineDownIcon, "back");
}
