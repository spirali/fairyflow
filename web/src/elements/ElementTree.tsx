import {
  CircleIcon,
  CodeIcon,
  type Icon,
  ImageIcon,
  LineSegmentIcon,
  RectangleIcon,
  RowsIcon,
  TextTIcon,
} from "@phosphor-icons/react";
import { type KeyboardEvent, type MouseEvent, useEffect, useRef } from "react";
import { type NodeRendererProps, Tree, type TreeApi } from "react-arborist";
import { InlineRename } from "../app/InlineRename";
import { renameRegistry } from "../app/renameRegistry";
import { useElementSize } from "../app/useElementSize";
import { send } from "../connection/client";
import type { TreeRow } from "../connection/generated/TreeRow";
import { useEditor } from "../connection/store";
import { promptControl } from "../console/promptControl";

const KIND_ICONS: Record<string, Icon> = {
  rect: RectangleIcon,
  ellipse: CircleIcon,
  line: LineSegmentIcon,
  text: TextTIcon,
  code: CodeIcon,
  image: ImageIcon,
  group: RowsIcon,
  stack: RowsIcon,
};

function clickRow(event: MouseEvent, id: string) {
  if (promptControl.active()) {
    promptControl.insert(id);
    return;
  }
  const { selection } = useEditor.getState();
  let ids = [id];
  if (event.ctrlKey || event.metaKey || event.shiftKey) {
    ids = selection.includes(id) ? selection.filter((x) => x !== id) : [...selection, id];
  }
  send({ type: "select", ids });
}

function Row({ node, style }: NodeRendererProps<TreeRow>) {
  const row = node.data;
  const selected = useEditor((s) => s.selection.includes(row.id));
  const KindIcon = KIND_ICONS[row.kind] ?? RectangleIcon;
  return (
    <div
      style={style}
      data-element-row={row.id}
      data-kind={row.kind}
      data-selected={selected || undefined}
      onMouseDown={(event) => {
        if (promptControl.active()) event.preventDefault();
      }}
      onClick={(event) => clickRow(event, row.id)}
      onDoubleClick={() => node.edit()}
      className={`flex h-[24px] items-center gap-2 rounded-sm px-1 ${
        selected ? "bg-accent-800 text-accent-100" : "text-neutral-300"
      }`}
    >
      <KindIcon size={14} className="shrink-0" />
      {node.isEditing ? (
        <InlineRename
          value={row.name ?? row.id}
          onCommit={(name) => node.submit(name)}
          onCancel={() => node.reset()}
        />
      ) : (
        <>
          <span className="truncate">{row.name ?? row.id}</span>
          {row.name && <span className="text-neutral-500">{row.id}</span>}
        </>
      )}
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

  const last = selection[selection.length - 1];
  useEffect(() => {
    if (last) api.current?.scrollTo(last);
  }, [last]);

  return (
    <section
      className="flex min-h-0 flex-1 flex-col gap-[6px] p-[10px]"
      onPointerDownCapture={() => setFocusArea("tree")}
    >
      <div
        role="heading"
        aria-level={2}
        className="text-[11px] tracking-[.06em] text-neutral-400 uppercase"
      >
        Elements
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
          childrenAccessor={(row) => (row.children.length > 0 ? row.children : null)}
          width={size.width}
          height={size.height}
          rowHeight={24}
          indent={18}
          disableDrag
          disableDrop
          disableMultiSelection
          openByDefault
          onRename={({ id, name }) => send({ type: "rename_element", id, name: name || null })}
        >
          {Row}
        </Tree>
      </div>
    </section>
  );
}
