import { send } from "../connection/client";
import type { LayoutAction } from "../connection/generated/LayoutAction";
import { type GridFields, type StaggerFields, type EditorState, useEditor } from "../connection/store";
import { isRun, layoutAction, parentOf } from "../app/layoutActions";

let nextSeq = 1;

/** Why Arrange in grid can't take these elements, or `true` (spec edge case). */
export function canArrange(state: EditorState, ids: string[]): true | string {
  if (ids.length === 0) return "Select the elements to arrange.";
  if (ids.some((id) => isRun(parentOf(state.tree, id)))) {
    return "Children of a row or column are placed by it.";
  }
  return true;
}

/** Why Stagger births can't take these elements, or `true` (spec edge case). */
export function canStagger(ids: string[]): true | string {
  return ids.length >= 2 ? true : "Select two or more elements.";
}

/** The selection's top-left on the slide, from the frame's geometry. */
function selectionOrigin(state: EditorState): [number, number] {
  const bounds = state.geometry?.bounds ?? [];
  if (bounds.length === 0) return [0, 0];
  return [Math.round(Math.min(...bounds.map((b) => b.x))), Math.round(Math.min(...bounds.map((b) => b.y)))];
}

/** Defaults of data-model.md "Grid Settings". */
export function gridDefaults(state: EditorState, targets: string[]): GridFields {
  const copies = targets.length === 1;
  const cols = copies ? 3 : Math.ceil(Math.sqrt(targets.length));
  const rows = copies ? 2 : Math.ceil(targets.length / cols);
  return {
    source: copies ? "copies" : "selection",
    cols,
    rows,
    gapX: 20,
    gapY: 20,
    cell: null,
    origin: selectionOrigin(state),
    order: "rows",
    by: "position",
    group: false,
  };
}

export function gridAction(targets: string[], f: GridFields): LayoutAction {
  return {
    type: "grid",
    targets,
    source: f.source,
    cols: f.cols,
    rows: f.rows,
    gap: [f.gapX, f.gapY],
    cell: f.cell,
    at: f.origin,
    order: f.order,
    by: f.by,
    group: f.group,
  };
}

export function staggerAction(targets: string[], f: StaggerFields): LayoutAction {
  return { type: "stagger", ids: targets, start: f.start, order: f.order, fade: f.fade, cues: f.cues };
}

/** Where a popover opens: next to the control that opened it, or the selection's top right. */
function anchorFrom(element?: Element | null): { x: number; y: number } {
  if (element) {
    const box = element.getBoundingClientRect();
    return { x: box.left, y: box.bottom + 6 };
  }
  const slide = document.querySelector("[data-testid=slide]")?.getBoundingClientRect();
  const state = useEditor.getState();
  const bounds = state.geometry?.bounds ?? [];
  if (!slide || bounds.length === 0) return { x: window.innerWidth / 2 - 130, y: 120 };
  const scale = slide.width / state.resolution[0];
  const right = Math.max(...bounds.map((b) => b.x + b.w));
  const top = Math.min(...bounds.map((b) => b.y));
  return { x: slide.left + right * scale + 8, y: slide.top + top * scale };
}

export function openGrid(targets: string[], from?: Element | null): void {
  const state = useEditor.getState();
  const fields = gridDefaults(state, targets);
  useEditor.setState({
    popover: { kind: "grid", targets, fields, anchor: anchorFrom(from) },
    dryRun: null,
  });
  preview();
}

export function openStagger(targets: string[], from?: Element | null): void {
  const state = useEditor.getState();
  const fields: StaggerFields = { start: state.currentSegment + 1, order: "top", fade: true, cues: false };
  useEditor.setState({
    popover: { kind: "stagger", targets, fields, anchor: anchorFrom(from) },
    dryRun: null,
  });
  preview();
}

let framePending = false;

/** Sends the open popover's command as a dry run, at most once per animation frame (R-12). */
export function preview(): void {
  if (framePending) return;
  framePending = true;
  requestAnimationFrame(() => {
    framePending = false;
    const popover = useEditor.getState().popover;
    if (!popover) return;
    const action =
      popover.kind === "grid"
        ? gridAction(popover.targets, popover.fields)
        : staggerAction(popover.targets, popover.fields);
    send({ type: "dry_run", seq: nextSeq++, action });
  });
}

export function updateGrid(change: Partial<GridFields>): void {
  const popover = useEditor.getState().popover;
  if (popover?.kind !== "grid") return;
  useEditor.setState({ popover: { ...popover, fields: { ...popover.fields, ...change } } });
  preview();
}

export function updateStagger(change: Partial<StaggerFields>): void {
  const popover = useEditor.getState().popover;
  if (popover?.kind !== "stagger") return;
  useEditor.setState({ popover: { ...popover, fields: { ...popover.fields, ...change } } });
  preview();
}

export function closePopover(): void {
  if (useEditor.getState().popover) send({ type: "dry_run_clear" });
  useEditor.setState({ popover: null, dryRun: null });
}

export function applyPopover(): void {
  const popover = useEditor.getState().popover;
  if (!popover) return;
  const action =
    popover.kind === "grid"
      ? gridAction(popover.targets, popover.fields)
      : staggerAction(popover.targets, popover.fields);
  useEditor.setState({ popover: null, dryRun: null });
  layoutAction(action);
}
