import { LinkSimpleIcon, LinkIcon } from "@phosphor-icons/react";
import { Fragment, type ReactNode, useEffect } from "react";
import { send } from "../connection/client";
import { useEditor } from "../connection/store";
import type { PropertyRow } from "../connection/generated/PropertyRow";
import { BoundField } from "./fields/BoundField";
import { ColorField } from "./fields/ColorField";
import { ChoiceField, DragLabel, NumberField, Switch, TextField } from "./fields/Field";
import { formatNumber } from "./fields/format";
import { LengthField } from "./fields/LengthField";
import { Marker } from "./Marker";
import { panelEdit, useGesture } from "./usePanelEdit";

const HEAD_STYLES = ["none", "triangle", "chevron", "dot"];

/** The number a row's label drag starts from, if the row is a plain number. */
function dragStart(row: PropertyRow): number | null {
  // A bound row is changed through its expression, not by dragging its label.
  if (row.binding) return null;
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
  // A bound pair has one expression, shown at `x`; `y` shows its value and where it comes from.
  if (row.binding?.key === "pos" && row.member === "y" && targets.length === 1 && v.type === "number") {
    return (
      <span data-testid="pos-follows-x" className="flex h-[24px] items-center gap-2 text-[12px] text-neutral-500">
        <span className="text-neutral-300">{formatNumber(v.value)}</span>
        <span>set together with x</span>
      </span>
    );
  }
  if (row.binding && targets.length === 1) {
    const valueText =
      v.type === "number"
        ? formatNumber(v.value)
        : v.type === "length"
          ? formatNumber(v.px)
          : v.type === "color"
            ? v.value
            : v.type === "pair"
              ? `(${formatNumber(v.value[0])}, ${formatNumber(v.value[1])})`
              : "";
    return <BoundField targets={targets} binding={row.binding} valueText={valueText} editable={editable} />;
  }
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
      return <TextField targets={targets} member={row.member} value={v.value} problem={row.problem} />;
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
      return <span className="text-[12px] text-neutral-500">none</span>;
  }
}

/** An unbound x or y row of one element that can be edited. */
function canBind(row: PropertyRow): boolean {
  return (row.member === "x" || row.member === "y") && !row.binding && row.editable;
}

/** Binds x or y to another element's edge: pick it on the canvas, keeping where this one is. */
function BindButton({ id, member, wide }: { id: string; member: "x" | "y" | "pos"; wide?: boolean }) {
  const stop = () => {
    if (useEditor.getState().pick) {
      useEditor.setState({ pick: null });
      send({ type: "pick_mode", on: false });
    }
  };
  useEffect(() => stop, []);
  const start = () => {
    useEditor.setState({
      pick: {
        onPick: (reference) => {
          const target = reference === "slide" ? "slide" : reference.split(".")[0];
          panelEdit([id], { type: "bind_to", member, to: target });
        },
      },
    });
    send({ type: "pick_mode", on: true });
  };
  return (
    <button
      type="button"
      data-testid={`bind-${member}`}
      title={
        member === "pos"
          ? "Bind x and y to another element: click it on the canvas"
          : `Bind ${member} to another element: click it on the canvas`
      }
      aria-label={member === "pos" ? "bind position to another element" : `bind ${member} to another element`}
      className={`flex h-[24px] shrink-0 items-center justify-center gap-1 text-neutral-500 hover:text-neutral-100 ${wide ? "px-2 text-[11px]" : "w-[18px]"}`}
      onClick={start}
    >
      {member === "pos" ? <LinkIcon size={13} /> : <LinkSimpleIcon size={12} />}
      {wide && "Bind position to…"}
    </button>
  );
}

/**
 * The property grid (mock 8a): `12px | 52px | 1fr`, a marker, a label and the value, with a
 * divider between sections.
 */
export function PropertyGrid({
  targets,
  rows,
  readOnly,
  extra,
}: {
  targets: string[];
  rows: PropertyRow[];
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
        return (
          <Fragment key={row.member}>
            {divider && <div className="col-span-3 h-px bg-divider" />}
            <div className="contents" data-member={row.member} data-state={row.state}>
              <span className="pt-[6px]">
                <Marker state={row.state} id={id} member={row.member} />
              </span>
              <span className="flex h-[24px] items-center gap-[2px] truncate text-neutral-400">
                <RowLabel targets={targets} row={row} readOnly={readOnly} />
                {canBind(row) && id && <BindButton id={id} member={row.member as "x" | "y"} />}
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
            {canBind(row) && id && row.member === "y" && !readOnly && (
              <div className="col-span-3 flex justify-end">
                <BindButton id={id} member="pos" wide />
              </div>
            )}
          </Fragment>
        );
      })}
      {extra}
    </div>
  );
}

export { formatNumber };
