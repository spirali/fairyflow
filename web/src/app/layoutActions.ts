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
  return row?.run === true;
}

/** Why the editor would refuse a layout action for the selection, or `true`. The editor asks the
 * core (`PanelView.layout_actions`) rather than repeating its rules (feature 024, FR-012). */
export function layoutEnabled(state: EditorState, id: string): true | string {
  // A server that does not send the list yet (an older one) leaves every action available.
  const action = state.panel?.layout_actions?.find((a) => a.id === id);
  if (!action || action.enabled) return true;
  return action.reason ?? "Not available for this selection.";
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

/** Group, Wrap in column and Wrap in row, for the palette and the Ctrl+G menu (R-14). */
export function registerLayoutActions(getState: () => EditorState): void {
  register({
    id: "insert.group",
    consoleName: "Group()",
    label: "Group",
    icon: SelectionIcon,
    enabled: (state) => layoutEnabled(state, "group"),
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
    enabled: (state) => layoutEnabled(state, "expand"),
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
    enabled: (state) => layoutEnabled(state, "group"),
    run: () => layoutAction({ type: "group", ids: getState().selection }),
  });
  register({
    id: "wrap.column",
    consoleName: "Column()",
    label: "Wrap in column",
    icon: RowsIcon,
    enabled: (state) => layoutEnabled(state, "wrap_column"),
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
    enabled: (state) => layoutEnabled(state, "wrap_row"),
    run: () => layoutAction({ type: "wrap", ids: getState().selection, direction: "row" }),
  });
}
