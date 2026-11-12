import { Fragment, type ReactNode } from "react";
import { useEditor } from "../connection/store";
import type { PositionView } from "../connection/generated/PositionView";
import type { PropertyRow } from "../connection/generated/PropertyRow";
import type { RelationView } from "../connection/generated/RelationView";
import { ColorField } from "./fields/ColorField";
import { ChoiceField, DragLabel, NumberField, Switch, TextField } from "./fields/Field";
import { formatNumber } from "./fields/format";
import { LengthField } from "./fields/LengthField";
import { Marker } from "./Marker";
import { RelationPopover } from "./RelationPopover";
import { panelEdit, useGesture } from "./usePanelEdit";

const HEAD_STYLES = ["none", "triangle", "chevron", "dot"];

/** The number a row's label drag starts from, if the row is a plain number. */
function dragStart(row: PropertyRow): number | null {
  if (row.value.type === "number") return row.value.value;
  if (row.value.type === "length" && !row.value.fill && !row.value.rel) return row.value.px;
  return null;
}

/** A row's label; on number rows, dragging it sideways changes the value live (FR-005). */
function RowLabel({ targets, row, readOnly }: { targets: string[]; row: PropertyRow; readOnly: boolean }) {
  const gesture = useGesture(targets, row.member);
  const start = dragStart(row);
  const text = (
    <span className="truncate" title={row.label}>
      {row.label}
    </span>
  );
  if (start === null || readOnly || !row.editable) return text;
  return <DragLabel gesture={gesture} start={() => start} member={row.member} toValue={(v) => v} label={text} />;
}

function stateHint(row: PropertyRow): string | null {
  if (row.state === "on_key") return "on keyframe";
  if (row.state === "interpolated") return "interpolated";
  return row.hint;
}

/** The value cell of one row. */
function Value({ targets, row, readOnly }: { targets: string[]; row: PropertyRow; readOnly: boolean }) {
  const editable = row.editable && !readOnly;
  const v = row.value;
  const hint = stateHint(row);
  if (row.units.length > 0 || v.type === "length")
    return <LengthField targets={targets} row={row} editable={editable} />;
  switch (v.type) {
    case "number":
      return (
        <NumberField
          targets={targets}
          member={row.member}
          value={v.value}
          state={row.state}
          editable={editable}
          hint={hint}
        />
      );
    case "mixed":
      return (
        <NumberField
          targets={targets}
          member={row.member}
          value={null}
          placeholder="mixed"
          editable={editable}
        />
      );
    case "color":
      return (
        <ColorField targets={targets} member={row.member} value={v.value} state={row.state} editable={editable} />
      );
    case "stroke":
      return (
        <div className="grid min-w-0 grid-cols-[1fr_56px] gap-1">
          <ColorField
            targets={targets}
            member="stroke_color"
            value={v.color}
            state={row.state}
            editable={editable}
          />
          <NumberField
            targets={targets}
            member="stroke_width"
            value={v.width}
            state={row.state}
            editable={editable}
          />
        </div>
      );
    case "head":
      return (
        <div className="grid min-w-0 grid-cols-[1fr_56px] gap-1">
          <ChoiceField
            targets={targets}
            member={row.member}
            value={v.style}
            options={HEAD_STYLES}
            editable={editable}
          />
          <NumberField targets={targets} member={`${row.member}_size`} value={v.size} editable={editable} />
        </div>
      );
    case "text":
      return <TextField targets={targets} member={row.member} value={v.value} />;
    case "choice":
      return (
        <ChoiceField targets={targets} member={row.member} value={v.value} options={v.options} editable={editable} />
      );
    case "bool":
      return (
        <Switch
          on={v.value}
          label={row.member}
          disabled={!editable}
          onChange={(on) => panelEdit(targets, { type: "set", member: row.member, value: on })}
        />
      );
    case "pair":
      return (
        <div className="grid min-w-0 grid-cols-2 gap-1">
          {[0, 1].map((i) => (
            <NumberField
              key={i}
              targets={targets}
              member={`${row.member}-${i ? "y" : "x"}`}
              commitMember={row.member}
              testId={`field-${row.member}-${i}`}
              value={v.value[i]}
              state={row.state}
              editable={editable}
              toValue={(n) => (i ? [v.value[0], n] : [n, v.value[1]])}
            />
          ))}
        </div>
      );
    case "off":
      if (row.member === "pivot") return <span className="text-[12px] text-neutral-500">center</span>;
      if (row.member === "font" || row.member === "theme" || row.member === "size")
        return row.member === "size" ? (
          <NumberField
            targets={targets}
            member="size"
            value={null}
            placeholder={row.hint ?? ""}
            editable={editable}
          />
        ) : (
          <TextField targets={targets} member={row.member} value="" placeholder={row.hint ?? ""} />
        );
      return <span className="text-[12px] text-neutral-500">none</span>;
  }
}

/** Whether the relation popover of `id`'s `member` is open, kept in the store (research R-10). */
function useRelationOpen(id: string, member: string): [boolean, (open: boolean) => void] {
  const key = `${id}:${member}`;
  const open = useEditor((s) => s.relationOpen === key);
  const setOpen = (next: boolean) => {
    const current = useEditor.getState().relationOpen;
    if (next) useEditor.setState({ relationOpen: key });
    else if (current === key) useEditor.setState({ relationOpen: null });
  };
  return [open, setOpen];
}

/** The `ƒ expression` row of a relation; clicking it opens the popover (FR-014). */
function RelationRow({
  id,
  member,
  label,
  relation,
  readOnly,
}: {
  id: string;
  member: string;
  label: string;
  relation: RelationView;
  readOnly: boolean;
}) {
  const [open, setOpen] = useRelationOpen(id, member);
  const error = relation.error;
  const tone = error
    ? error.type === "cycle"
      ? "border-danger text-danger"
      : "border-warning text-warning"
    : open
      ? "border-accent bg-accent-900 text-accent-100"
      : "border-divider text-neutral-200";
  return (
    <>
      <Marker state={relation.offset_state} id={id} member={member === "end" ? "end" : "offset"} />
      <span className="truncate text-neutral-400">{label}</span>
      <RelationPopover
        id={id}
        relation={relation}
        open={open}
        onOpenChange={setOpen}
        readOnly={readOnly}
        trigger={
          <button
            type="button"
            data-testid={`relation-${member}`}
            title={relation.expression}
            className={`flex h-[24px] min-w-0 items-center gap-1 rounded-sm border px-[6px] text-left font-mono text-[11px] ${tone}`}
          >
            <span className={error ? "" : "text-accent-300"}>{error ? "⚠" : "ƒ"}</span>
            <span className="truncate">{relation.expression}</span>
          </button>
        }
      />
    </>
  );
}

/** An absolute position row's menu: "→ make relative" opens the popover with Pick (FR-016). */
function MakeRelative({ id, readOnly }: { id: string; readOnly: boolean }) {
  // The same key as the relation row it becomes, so the popover stays open (FR-015).
  const [open, setOpen] = useRelationOpen(id, "position");
  if (readOnly) return null;
  const empty: RelationView = {
    own_anchor: "top_left",
    reference: "",
    reference_expression: "",
    reference_id: null,
    anchor: "center",
    allowed_anchors: ["top_left", "top", "top_right", "left", "center", "right", "bottom_left", "bottom", "bottom_right", "baseline"],
    offset: [0, 0],
    offset_state: "static",
    expression: "",
    error: null,
  };
  return (
    <RelationPopover
      id={id}
      relation={empty}
      open={open}
      onOpenChange={setOpen}
      readOnly={readOnly}
      startPicking
      trigger={
        <button
          type="button"
          data-testid="make-relative"
          className="btn btn-ghost col-span-3 justify-self-start"
          // `.btn` is outside Tailwind's layers, so its size is set here, as the lifetime buttons do.
          style={{ height: 20, padding: "0 4px", fontSize: 11 }}
        >
          → make relative
        </button>
      }
    />
  );
}

/**
 * The property grid (mock 8a): `12px | 52px | 1fr`, a marker, a label and the value, with a
 * divider between sections. A related position is one `ƒ` row instead of x and y.
 */
export function PropertyGrid({
  targets,
  rows,
  position,
  readOnly,
  extra,
}: {
  targets: string[];
  rows: PropertyRow[];
  position?: PositionView;
  readOnly: boolean;
  extra?: ReactNode;
}) {
  const id = targets.length === 1 ? targets[0] : null;
  let section = "";
  return (
    <div
      data-testid="property-grid"
      className="grid items-start gap-x-[6px] gap-y-[6px] text-[12px]"
      style={{ gridTemplateColumns: "12px 52px minmax(0,1fr)" }}
    >
      {rows.map((row) => {
        const divider = section !== "" && row.section !== section;
        section = row.section;
        if (position?.relation && (row.member === "x" || row.member === "y")) {
          if (row.member === "y" || !id) return null;
          return (
            <div key="position" className="contents" data-member="position">
              <RelationRow id={id} member="position" label="pos" relation={position.relation} readOnly={readOnly} />
            </div>
          );
        }
        if (row.member === "end" && position?.end_relation && id) {
          return (
            <div key="end" className="contents" data-member="end">
              <RelationRow id={id} member="end" label="end" relation={position.end_relation} readOnly={readOnly} />
            </div>
          );
        }
        return (
          <Fragment key={row.member}>
            {divider && <div className="col-span-3 h-px bg-divider" />}
            <div className="contents" data-member={row.member} data-state={row.state}>
              <span className="pt-[6px]">
                <Marker state={row.state} id={id} member={row.member} />
              </span>
              <span className="flex h-[24px] items-center truncate text-neutral-400">
                <RowLabel targets={targets} row={row} readOnly={readOnly} />
              </span>
              {row.optional && id ? (
                // The switch leads the value cell, so the 52 px label keeps its whole word.
                <div className="flex min-w-0 items-start gap-[6px]">
                  <span className="flex h-[24px] items-center">
                    <Switch
                      on={row.value.type !== "off"}
                      label={row.member}
                      disabled={readOnly}
                      onChange={(on) => panelEdit(targets, { type: "switch", member: row.member, on })}
                    />
                  </span>
                  <div className="min-w-0 flex-1">
                    <Value targets={targets} row={row} readOnly={readOnly} />
                  </div>
                </div>
              ) : (
                <Value targets={targets} row={row} readOnly={readOnly} />
              )}
            </div>
            {row.member === "y" && position?.mode === "absolute" && id && (
              <MakeRelative id={id} readOnly={readOnly} />
            )}
          </Fragment>
        );
      })}
      {extra}
    </div>
  );
}

export { formatNumber };
