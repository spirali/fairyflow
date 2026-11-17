import { ColumnsIcon, GridFourIcon, RowsIcon, SelectionIcon, StackIcon } from "@phosphor-icons/react";
import { canArrange, canStagger, openGrid, openStagger } from "../canvas/popovers";
import { send } from "../connection/client";
import type { LayoutAction } from "../connection/generated/LayoutAction";
import type { TreeRow } from "../connection/generated/TreeRow";
import type { EditorState } from "../connection/store";
import { newRequest } from "../properties/usePanelEdit";
import { register } from "./actions";

/** The row holding `id` in the tree: its parent row, `null` at the top level, `undefined` if absent. */
export function parentOf(tree: TreeRow[], id: string, parent: TreeRow | null = null): TreeRow | null | undefined {
  for (const row of tree) {
    if (row.id === id) return parent;
    const found = parentOf(row.children, id, row);
    if (found !== undefined) return found;
  }
  return undefined;
}

export function isRun(row: TreeRow | null | undefined): boolean {
  return row?.kind === "row" || row?.kind === "column";
}

/** Why the selection can't be grouped or wrapped, or `true` (contracts/ui.md "Ctrl+G menu").
 * Wrapping takes any two or more elements: children of a row or column are wrapped in their slot,
 * elements of different parents at the top level. */
export function canGroup(state: EditorState, wrapping: boolean): true | string {
  const { selection, tree } = state;
  if (selection.length < 2) {
    return wrapping ? "Select two or more elements." : "Select two or more elements in the same group.";
  }
  if (wrapping) return true;
  const parents = new Set(selection.map((id) => parentOf(tree, id)?.id ?? null));
  if (parents.size > 1) return "Select two or more elements in the same parent.";
  return true;
}

/** Runs a layout action as a console command, answered like a panel edit (R-01). */
export function layoutAction(action: LayoutAction): number {
  const request = newRequest();
  send({ type: "layout_action", request, action });
  return request;
}

/** Group, Wrap in column and Wrap in row, for the palette and the Ctrl+G menu (R-14). */
export function registerLayoutActions(getState: () => EditorState): void {
  register({
    id: "group",
    consoleName: "Group()",
    label: "Group",
    icon: SelectionIcon,
    shortcut: "Ctrl G",
    enabled: (state) => canGroup(state, false),
    run: () => layoutAction({ type: "group", ids: getState().selection }),
  });
  register({
    id: "wrap.column",
    consoleName: "Column()",
    label: "Wrap in column",
    icon: RowsIcon,
    enabled: (state) => canGroup(state, true),
    run: () => layoutAction({ type: "wrap", ids: getState().selection, direction: "column" }),
  });
  register({
    id: "grid",
    consoleName: "grid()",
    label: "Arrange in grid…",
    icon: GridFourIcon,
    enabled: (state) => canArrange(state, state.selection),
    run: () => openGrid(getState().selection),
  });
  register({
    id: "stagger",
    consoleName: "stagger_births()",
    label: "Stagger births…",
    icon: StackIcon,
    enabled: (state) => canStagger(state.selection),
    run: () => openStagger(getState().selection),
  });
  register({
    id: "wrap.row",
    consoleName: "Row()",
    label: "Wrap in row",
    icon: ColumnsIcon,
    enabled: (state) => canGroup(state, true),
    run: () => layoutAction({ type: "wrap", ids: getState().selection, direction: "row" }),
  });
}
