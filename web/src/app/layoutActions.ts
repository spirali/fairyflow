import {
  ArrowsOutIcon,
  ColumnsIcon,
  GridFourIcon,
  PuzzlePieceIcon,
  RowsIcon,
  SelectionIcon,
  StackIcon,
} from "@phosphor-icons/react";
import { canArrange, canStagger, openGrid, openStagger } from "../canvas/popovers";
import { send } from "../connection/client";
import { useEditor } from "../connection/store";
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

/** Ends an inline text edit before a toolbar button acts, as one undo step. */
function commitEditor(): void {
  if (useEditor.getState().markup) send({ type: "editor_commit" });
}

/** The Group, Column and Row toolbar buttons (feature 018). */
export const LAYOUT_BUTTONS = ["insert.group", "insert.column", "insert.row", "element.expand"] as const;

/** The kinds whose size can be set, so that they can expand. */
const EXPANDABLE = new Set(["rect", "ellipse", "image", "group", "row", "column"]);

function rowOf(tree: TreeRow[], id: string): TreeRow | undefined {
  for (const row of tree) {
    if (row.id === id) return row;
    const found = rowOf(row.children, id);
    if (found) return found;
  }
  return undefined;
}

/** Group, Wrap in column and Wrap in row, for the palette and the Ctrl+G menu (R-14). */
export function registerLayoutActions(getState: () => EditorState): void {
  register({
    id: "insert.group",
    consoleName: "Group()",
    label: "Group",
    icon: SelectionIcon,
    enabled: (state) => {
      const { selection, tree } = state;
      if (selection.length === 0) return "A group needs at least one element — select some first.";
      const parents = new Set(selection.map((id) => parentOf(tree, id)?.id ?? null));
      if (parents.size > 1) return "Select elements in the same group.";
      return true;
    },
    run: () => {
      commitEditor();
      layoutAction({ type: "group", ids: getState().selection });
    },
  });
  // Feature 023: a programmable component of the registered generator, in the middle of the slide.
  register({
    id: "insert.component",
    consoleName: "Component()",
    label: "Component",
    icon: PuzzlePieceIcon,
    enabled: () => true,
    run: () => {
      commitEditor();
      layoutAction({ type: "component", generator: null });
    },
  });
  register({
    id: "element.expand",
    consoleName: "expand()",
    label: "Expand",
    icon: ArrowsOutIcon,
    enabled: (state) => {
      if (state.selection.length === 0) return "Select one or more elements.";
      const rows = state.selection.map((id) => rowOf(state.tree, id));
      if (rows.some((row) => !row || !EXPANDABLE.has(row.kind))) {
        return "Only rectangles, ellipses, images and groups can expand.";
      }
      return true;
    },
    run: () => {
      commitEditor();
      layoutAction({ type: "expand", ids: getState().selection });
    },
  });
  for (const [id, label, direction, icon] of [
    ["insert.column", "Column", "column", RowsIcon],
    ["insert.row", "Row", "row", ColumnsIcon],
  ] as const) {
    register({
      id,
      consoleName: `${label}()`,
      label,
      icon,
      enabled: () => true,
      run: () => {
        commitEditor();
        const { selection } = getState();
        layoutAction(
          selection.length > 0
            ? { type: "wrap", ids: selection, direction }
            : { type: "insert_run", direction },
        );
      },
    });
  }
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
