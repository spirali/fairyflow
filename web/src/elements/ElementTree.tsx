import {
  CaretDownIcon,
  CaretRightIcon,
  BezierCurveIcon,
  BoundingBoxIcon,
  CircleIcon,
  CodeIcon,
  ColumnsIcon,
  type Icon,
  ImageIcon,
  LineSegmentIcon,
  PuzzlePieceIcon,
  RectangleIcon,
  RowsIcon,
  TextTIcon,
} from "@phosphor-icons/react";
import {
  type KeyboardEvent,
  type MouseEvent,
  type PointerEvent as ReactPointerEvent,
  useEffect,
  useRef,
  useState,
} from "react";
import {
  type CursorProps,
  type NodeApi,
  type NodeRendererProps,
  Tree,
  type TreeApi,
} from "react-arborist";
import { InlineRename } from "../app/InlineRename";
import { renameRegistry } from "../app/renameRegistry";
import { useElementSize } from "../app/useElementSize";
import { send } from "../connection/client";
import type { TreeRow } from "../connection/generated/TreeRow";
import { useEditor } from "../connection/store";
import { shortestReference } from "./reference";
import { promptControl } from "../console/promptControl";

const LIFETIME_CELLS = 8;
const LIFETIME_WIDTH = 112;

export const KIND_ICONS: Record<string, Icon> = {
  rect: RectangleIcon,
  ellipse: CircleIcon,
  line: LineSegmentIcon,
  // Lines and arrows are paths (feature 012).
  path: BezierCurveIcon,
  text: TextTIcon,
  code: CodeIcon,
  image: ImageIcon,
  group: BoundingBoxIcon,
  row: ColumnsIcon,
  column: RowsIcon,
  component: PuzzlePieceIcon,
};

function clickRow(event: MouseEvent, id: string) {
  // A relation popover picking its reference takes the click (FR-015).
  const pick = useEditor.getState().pick;
  if (pick) {
    pick.onPick(id);
    useEditor.setState({ pick: null });
    send({ type: "pick_mode", on: false });
    return;
  }
  if (promptControl.active()) {
    promptControl.insert(shortestReference(useEditor.getState().tree, id));
    return;
  }
  const { selection } = useEditor.getState();
  let ids = [id];
  if (event.ctrlKey || event.metaKey || event.shiftKey) {
    ids = selection.includes(id) ? selection.filter((x) => x !== id) : [...selection, id];
  }
  send({ type: "select", ids });
}

/** The eight segments shown, centred on the current one and clamped at the ends. */
function lifetimeWindow(current: number, total: number): number {
  return Math.max(0, Math.min(current - 3, Math.max(0, total - LIFETIME_CELLS)));
}

function LifetimeRuler() {
  const current = useEditor((s) => s.currentSegment);
  const total = useEditor((s) => s.segments.length);
  const start = lifetimeWindow(current, total);
  return (
    <div
      data-testid="lifetime-ruler"
      className="grid font-mono text-[9px] text-neutral-500"
      style={{ width: LIFETIME_WIDTH, gridTemplateColumns: `repeat(${LIFETIME_CELLS}, 1fr)` }}
    >
      {Array.from({ length: Math.min(LIFETIME_CELLS, total) }, (_, offset) => {
        const index = start + offset;
        return (
          <span
            key={index}
            className={`text-center ${index === current ? "rounded-[2px] bg-accent-900 text-accent-200" : ""}`}
          >
            {index + 1}
          </span>
        );
      })}
    </div>
  );
}

function LifetimeBar({ row, selected }: { row: TreeRow; selected: boolean }) {
  const current = useEditor((s) => s.currentSegment);
  const total = useEditor((s) => s.segments.length);
  const area = useRef<HTMLDivElement>(null);
  const [preview, setPreview] = useState<{ from: number; to: number } | null>(null);
  const start = lifetimeWindow(current, total);
  const from = preview?.from ?? row.born ?? 0;
  const to = preview?.to ?? row.dies ?? total - 1;
  const left = Math.max(from - start, 0);
  const right = Math.min(to - start + 1, LIFETIME_CELLS);
  if (right <= left) return <div style={{ width: LIFETIME_WIDTH }} className="shrink-0" />;
  const cell = 100 / LIFETIME_CELLS;

  const segmentAt = (clientX: number) => {
    const box = area.current!.getBoundingClientRect();
    const offset = Math.floor((clientX - box.left) / (box.width / LIFETIME_CELLS));
    return Math.max(0, Math.min(total - 1, start + offset));
  };
  const drag = (edge: "from" | "to") => (event: ReactPointerEvent<HTMLDivElement>) => {
    event.stopPropagation();
    event.currentTarget.setPointerCapture(event.pointerId);
    const target = event.currentTarget;
    let latest = { from, to };
    const move = (moved: PointerEvent) => {
      const index = segmentAt(moved.clientX);
      latest =
        edge === "from"
          ? { from: Math.min(index, latest.to), to: latest.to }
          : { from: latest.from, to: Math.max(index, latest.from) };
      setPreview(latest);
    };
    const up = () => {
      target.removeEventListener("pointermove", move);
      target.removeEventListener("pointerup", up);
      setPreview(null);
      if (latest.from !== from || latest.to !== to) {
        send({
          type: "set_lifetime",
          id: row.id,
          from: latest.from === 0 ? null : latest.from,
          to: latest.to === total - 1 ? null : latest.to,
        });
      }
    };
    target.addEventListener("pointermove", move);
    target.addEventListener("pointerup", up);
  };

  const handle = (edge: "from" | "to", position: number) => (
    <div
      data-lifetime-handle={edge}
      onPointerDown={drag(edge)}
      onClick={(event) => event.stopPropagation()}
      className="absolute top-1/2 h-[12px] w-[3px] -translate-x-1/2 -translate-y-1/2 cursor-ew-resize bg-accent-200"
      style={{ left: `${position * cell}%` }}
    />
  );
  return (
    <div
      ref={area}
      data-lifetime={row.id}
      className="relative h-full shrink-0"
      style={{ width: LIFETIME_WIDTH }}
    >
      <div
        className={`absolute top-1/2 -translate-y-1/2 ${
          selected
            ? "h-[6px] bg-accent"
            : row.alive
              ? "h-[4px] bg-neutral-600"
              : "h-0 border-t border-dashed border-neutral-600"
        }`}
        style={{ left: `${left * cell}%`, width: `${(right - left) * cell}%` }}
      />
      {selected && from - start >= 0 && handle("from", left)}
      {selected && to - start < LIFETIME_CELLS && handle("to", right)}
    </div>
  );
}

const GROUP_KINDS = new Set(["group", "row", "column"]);

/** The row ids in tree order, parents before their children. */
function treeOrder(rows: TreeRow[], into: string[] = []): string[] {
  for (const row of rows) {
    into.push(row.id);
    treeOrder(row.children, into);
  }
  return into;
}

/** How many children the row `id` has. */
function childCount(rows: TreeRow[], id: string): number {
  for (const row of rows) {
    if (row.id === id) return row.children.length;
    const found = childCount(row.children, id);
    if (found >= 0) return found;
  }
  return -1;
}

/** Dragging a selected row takes the whole selection, in tree order; any other row, itself. */
function draggedIds(dragIds: string[]): string[] {
  const { selection, tree } = useEditor.getState();
  if (!dragIds.some((id) => selection.includes(id))) return dragIds;
  const order = treeOrder(tree);
  return [...selection].sort((a, b) => order.indexOf(a) - order.indexOf(b));
}

/** Whether `target` is one of `ids` or lies inside one of them. */
function isInside(target: NodeApi<TreeRow> | null, ids: string[]): boolean {
  for (let node = target; node && !node.isRoot; node = node.parent) {
    if (ids.includes(node.id)) return true;
  }
  return false;
}

/** The line that shows where a dragged element will land. */
function DropCursor({ top, left }: CursorProps) {
  return (
    <div
      data-testid="tree-drop-cursor"
      className="pointer-events-none absolute right-0 h-[2px] bg-accent"
      style={{ top, left }}
    />
  );
}

function Row({ node, style, dragHandle }: NodeRendererProps<TreeRow>) {
  const row = node.data;
  const selected = useEditor((s) => s.selection.includes(row.id));
  const KindIcon = KIND_ICONS[row.kind] ?? RectangleIcon;
  const renameError = useEditor((s) =>
    s.renameError?.target === "element" && s.renameError.id === row.id ? s.renameError : null,
  );
  return (
    <div
      style={style}
      data-element-row={row.id}
      data-kind={row.kind}
      data-alive={row.alive}
      data-locked={row.locked || undefined}
      title={row.locked ? "Generated by its component; edit the component's parameters" : undefined}
      data-selected={selected || undefined}
      data-drop-target={node.willReceiveDrop || undefined}
      onMouseDown={(event) => {
        if (promptControl.active()) event.preventDefault();
      }}
      onClick={(event) => clickRow(event, row.id)}
      onDoubleClick={() => !row.locked && node.edit()}
      className={`flex h-[24px] cursor-default items-center gap-2 rounded-sm px-1 select-none ${
        node.willReceiveDrop ? "ring-1 ring-accent " : ""
      }${
        selected
          ? "bg-accent-800 text-accent-100"
          : row.alive && !row.locked
            ? "text-neutral-300"
            : "text-neutral-500"
      }`}
    >
      {row.children.length > 0 && (
        <button
          type="button"
          aria-label={node.isOpen ? `Collapse ${row.name ?? row.id}` : `Expand ${row.name ?? row.id}`}
          data-tree-toggle={row.id}
          onClick={(event) => {
            event.stopPropagation();
            node.toggle();
          }}
          className="-mr-1 grid h-[16px] w-[12px] shrink-0 place-items-center text-neutral-500"
        >
          {node.isOpen ? <CaretDownIcon size={10} /> : <CaretRightIcon size={10} />}
        </button>
      )}
      {/* Only this part starts a drag; the lifetime bar's handles drag by pointer events. */}
      <div ref={dragHandle} className="flex min-w-0 flex-1 items-center gap-2">
      <KindIcon size={14} className="shrink-0" />
      {node.isEditing ? (
        <InlineRename
          value={renameError?.name ?? row.name ?? row.id}
          error={renameError?.message}
          onCommit={(name) => {
            useEditor.setState({ renameError: null });
            node.submit(name);
          }}
          onCancel={() => {
            useEditor.setState({ renameError: null });
            node.reset();
          }}
        />
      ) : (
        <>
          <span className="min-w-0 shrink-0 truncate">{row.name ?? row.id}</span>
          {row.name && <span className="min-w-0 truncate text-neutral-500">{row.id}</span>}
          <span className="flex-1" />
        </>
      )}
      </div>
      <LifetimeBar row={row} selected={selected} />
    </div>
  );
}

/** Keeps the list widget's own shortcuts out of the way of the editor's. */
function blockListKeys(event: KeyboardEvent) {
  if (!(event.target instanceof HTMLInputElement)) event.stopPropagation();
}

export function ElementTree() {
  const tree = useEditor((s) => s.tree);
  const selection = useEditor((s) => s.selection);
  const setFocusArea = useEditor((s) => s.setFocusArea);
  const container = useRef<HTMLDivElement>(null);
  const api = useRef<TreeApi<TreeRow> | null>(null);
  const size = useElementSize(container);

  useEffect(() => {
    renameRegistry.element = (id) => void api.current?.edit(id);
  }, []);

  // A refused name goes back into the field, to be corrected there.
  const renameError = useEditor((s) => s.renameError);
  useEffect(() => {
    if (renameError?.target === "element" && renameError.origin !== "panel")
      void api.current?.edit(renameError.id);
  }, [renameError]);

  // Open and closed groups are shared with the timeline (feature 013, R-10).
  const collapsed = useEditor((s) => s.treeCollapsed);
  useEffect(() => {
    const walk = (rows: TreeRow[]) => {
      for (const row of rows) {
        if (row.children.length === 0) continue;
        const node = api.current?.get(row.id);
        if (node) {
          if (collapsed.has(row.id) && node.isOpen) node.close();
          else if (!collapsed.has(row.id) && !node.isOpen) node.open();
        }
        walk(row.children);
      }
    };
    walk(tree);
  }, [collapsed, tree]);

  const last = selection[selection.length - 1];
  useEffect(() => {
    if (last) api.current?.scrollTo(last);
  }, [last]);

  return (
    <section
      data-docs-region="tree"
      className="flex h-full min-h-0 flex-col gap-[6px] p-[10px]"
      onPointerDownCapture={() => setFocusArea("tree")}
    >
      <div
        role="heading"
        aria-level={2}
        className="flex items-center justify-between text-[11px] tracking-[.06em] text-neutral-400 uppercase"
      >
        Elements
        <LifetimeRuler />
      </div>
      <div
        ref={container}
        className="min-h-0 flex-1"
        data-testid="element-tree"
        onKeyDownCapture={blockListKeys}
      >
        <Tree<TreeRow>
          ref={api}
          data={tree}
          // A group takes drops even when it is empty.
          childrenAccessor={(row) =>
            row.children.length > 0 || GROUP_KINDS.has(row.kind) ? row.children : null
          }
          width={size.width}
          height={size.height}
          rowHeight={24}
          indent={18}
          disableMultiSelection
          // The inside of a component changes only through its parameters.
          disableEdit={(row) => row.locked}
          disableDrag={(row) => row.locked}
          renderCursor={DropCursor}
          // Nothing lands inside what is being dragged (feature 016, FR-033).
          disableDrop={({ parentNode, dragNodes }) =>
            parentNode.data?.locked === true ||
            parentNode.data?.kind === "component" ||
            isInside(
              parentNode,
              draggedIds(dragNodes.map((n) => n.id)),
            )
          }
          onMove={({ dragIds, parentId, index }) => {
            // Dropped on the group's own row: it becomes the group's last child (FR-031).
            const overGroup = parentId !== null && api.current?.cursorOverFolder === true;
            send({
              type: "move_elements",
              ids: draggedIds(dragIds),
              parent: parentId,
              index: overGroup ? childCount(useEditor.getState().tree, parentId) : index,
            });
          }}
          openByDefault
          initialOpenState={Object.fromEntries([...collapsed].map((id) => [id, false]))}
          onToggle={(id) => {
            const node = api.current?.get(id);
            if (!node) return;
            const current = useEditor.getState().treeCollapsed;
            if (node.isOpen === !current.has(id)) return;
            const next = new Set(current);
            if (node.isOpen) next.delete(id);
            else next.add(id);
            useEditor.setState({ treeCollapsed: next });
          }}
          onRename={({ id, name }) => {
            useEditor.setState({ pendingRename: { target: "element", id, name } });
            send({ type: "rename_element", id, name: name || null });
          }}
        >
          {Row}
        </Tree>
      </div>
    </section>
  );
}
