import { BoundingBoxIcon, ColumnsIcon, RectangleIcon, RowsIcon } from "@phosphor-icons/react";
import { type NodeRendererProps, Tree } from "react-arborist";
import { useRef } from "react";
import { send } from "../connection/client";
import { openStagger } from "../canvas/popovers";
import type { ChildRow } from "../connection/generated/ChildRow";
import type { GroupView } from "../connection/generated/GroupView";
import { useElementSize } from "../app/useElementSize";
import { KIND_ICONS } from "../elements/ElementTree";
import { NumberField } from "./fields/Field";
import { Marker } from "./Marker";
import { PropertyGrid } from "./PropertyGrid";
import { DotGrid } from "./RelationPopover";
import { panelEdit } from "./usePanelEdit";

const DIRECTIONS = [
  { value: "none", label: "none", Icon: BoundingBoxIcon },
  { value: "row", label: "row", Icon: ColumnsIcon },
  { value: "column", label: "column", Icon: RowsIcon },
];

const DOTS: Record<string, [number, number]> = {
  top_left: [0, 0],
  top: [0.5, 0],
  top_right: [1, 0],
  left: [0, 0.5],
  center: [0.5, 0.5],
  right: [1, 0.5],
  bottom_left: [0, 1],
  bottom: [0.5, 1],
  bottom_right: [1, 1],
};

/** The dot that matches two fractions, if one does. */
export function dotFor(fx: number, fy: number): string | null {
  for (const [name, [x, y]] of Object.entries(DOTS)) if (x === fx && y === fy) return name;
  return null;
}

/** A 3×3 grid plus fraction fields for an alignment (design addendum). */
export function AlignGrid({
  targets,
  member,
  value,
  state,
  editable,
  onDot,
  testId,
}: {
  targets: string[];
  member: string;
  value: [number, number];
  state?: string;
  editable: boolean;
  onDot: (fx: number, fy: number) => void;
  testId: string;
}) {
  return (
    <div className="flex items-start gap-3">
      <DotGrid
        testId={testId}
        value={dotFor(value[0], value[1])}
        disabled={!editable}
        onPick={(name) => onDot(...DOTS[name])}
      />
      <div className="grid min-w-0 flex-1 grid-cols-2 gap-1">
        {[0, 1].map((i) => (
          <NumberField
            key={i}
            targets={targets}
            member={i ? "fy" : "fx"}
            commitMember={member}
            testId={`${testId}-${i ? "fy" : "fx"}`}
            label={i ? "fy" : "fx"}
            value={value[i]}
            state={state}
            editable={editable}
            toValue={(n) => (i ? [value[0], n] : [n, value[1]])}
          />
        ))}
      </div>
    </div>
  );
}

function ChildNode({ node, style, dragHandle }: NodeRendererProps<ChildRow>) {
  const row = node.data;
  const Icon = KIND_ICONS[row.kind] ?? RectangleIcon;
  return (
    <div
      ref={dragHandle}
      style={style}
      data-child-row={row.id}
      onClick={() => send({ type: "select", ids: [row.id] })}
      className="flex h-[22px] cursor-default items-center gap-2 rounded-sm px-1 text-neutral-300 hover:bg-neutral-800"
    >
      <Icon size={13} className="shrink-0" />
      <span className="truncate">{row.name ?? row.id}</span>
    </div>
  );
}

/** Direction, size, padding, alignment, gap, reserve and the children list (FR-023, 10a). */
export function GroupSection({ id, view, readOnly }: { id: string; view: GroupView; readOnly: boolean }) {
  const list = useRef<HTMLDivElement>(null);
  const size = useElementSize(list);
  const rows = [view.w, view.h, view.padding, ...(view.gap ? [view.gap] : []), ...(view.reserve ? [view.reserve] : [])];
  const align = view.align.value.type === "pair" ? view.align.value.value : ([0.5, 0.5] as [number, number]);
  return (
    <section data-testid="group-section" className="flex flex-col gap-2 border-t border-divider pt-3">
      <div className="text-[11px] tracking-[.06em] text-neutral-400 uppercase">Layout</div>
      <div data-testid="group-direction" className="seg self-start" role="radiogroup" aria-label="direction">
        {DIRECTIONS.map(({ value, label, Icon }) => (
          <label key={value} className="seg-opt" style={{ padding: "4px 10px", fontSize: 12 }}>
            <input
              type="radio"
              name={`direction-${id}`}
              value={value}
              checked={view.direction === value}
              disabled={readOnly}
              onChange={() => panelEdit([id], { type: "set", member: "direction", value })}
            />
            <Icon size={13} /> {label}
          </label>
        ))}
      </div>
      <PropertyGrid targets={[id]} rows={rows} readOnly={readOnly} />
      <div
        className="grid items-start gap-x-[6px] text-[12px]"
        style={{ gridTemplateColumns: "12px 52px minmax(0,1fr)" }}
        data-member="align"
      >
        <span className="pt-[6px]">
          <Marker state={view.align.state} id={id} member="align" />
        </span>
        <span className="pt-[4px] text-neutral-400">align</span>
        <AlignGrid
          targets={[id]}
          member="align"
          testId="group-align"
          value={align}
          state={view.align.state}
          editable={!readOnly}
          onDot={(fx, fy) => panelEdit([id], { type: "set", member: "align", value: [fx, fy] })}
        />
      </div>
      {view.children.length > 0 && (
        <>
          <div className="text-[11px] tracking-[.06em] text-neutral-400 uppercase">Children</div>
          <div
            ref={list}
            data-testid="group-children"
            style={{ height: Math.min(view.children.length, 8) * 22 + 2 }}
          >
            <Tree<ChildRow>
              data={view.children}
              width={size.width}
              height={size.height}
              rowHeight={22}
              indent={0}
              disableMultiSelection
              disableEdit
              disableDrag={readOnly}
              disableDrop={({ parentNode }) => !parentNode.isRoot}
              onMove={({ dragIds, index }) => {
                const from = view.children.findIndex((c) => c.id === dragIds[0]);
                panelEdit([id], {
                  type: "move_child",
                  child: dragIds[0],
                  index: index > from ? index - 1 : index,
                });
              }}
            >
              {ChildNode}
            </Tree>
          </div>
          <button
            type="button"
            data-testid="children-stagger"
            disabled={readOnly || view.children.length < 2}
            title={view.children.length < 2 ? "Select two or more elements." : undefined}
            onClick={(event) =>
              openStagger(
                view.children.map((c) => c.id),
                event.currentTarget,
              )
            }
            className="btn btn-secondary self-start"
            style={{ height: 24, padding: "0 10px", fontSize: 11.5 }}
          >
            Stagger births…
          </button>
        </>
      )}
    </section>
  );
}
