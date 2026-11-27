import { Fragment, type ReactNode, useEffect, useState } from "react";
import { send } from "../connection/client";
import { useEditor } from "../connection/store";
import type { PropertyRow } from "../connection/generated/PropertyRow";
import { BoundField } from "./fields/BoundField";
import { ColorField } from "./fields/ColorField";
import { DashField } from "./fields/DashField";
import { ChoiceField, focusField, NumberField, Switch, TextField } from "./fields/Field";
import { formatNumber } from "./fields/format";
import { LengthField } from "./fields/LengthField";
import { RowMenu } from "./RowMenu";
import { type Navigation, rowActions } from "./rowActions";
import { SourceGlyph } from "./SourceGlyph";
import { panelEdit } from "./usePanelEdit";

/** The value cell of one row. */
function Value({ targets, row, readOnly }: { targets: string[]; row: PropertyRow; readOnly: boolean }) {
  const editable = row.editable && !readOnly;
  const v = row.value;
  // Bound on any target (also when the targets differ): one spreadsheet-style field. The `y` of
  // a bound pair shows its value, and the expression is edited on `x`.
  if (row.any_bound) {
    const pairY = row.binding?.key === "pos" && row.member === "y";
    return <BoundField targets={targets} row={row} editable={editable && !pairY} />;
  }
  if (row.units.length > 0 || v.type === "length")
    return <LengthField targets={targets} row={row} editable={editable} />;
  switch (v.type) {
    case "number":
      return (
        <NumberField
          targets={targets}
          member={row.member}
          step={row.step}
          value={v.value}
          state={row.source}
          editable={editable}
          hint={row.hint}
        />
      );
    case "dash":
      return (
        <DashField
          targets={targets}
          value={v.text}
          preset={v.preset}
          presets={v.presets.map((p) => p.name)}
          state={row.source}
          editable={editable}
        />
      );
    case "mixed":
      if (row.member === "dash")
        return <DashField targets={targets} value="" preset="mixed" state={row.source} editable={editable} />;
      return (
        <NumberField
          targets={targets}
          member={row.member}
          step={row.step}
          value={null}
          placeholder="mixed"
          editable={editable}
        />
      );
    case "color":
      return (
        <ColorField targets={targets} member={row.member} value={v.value} state={row.source} editable={editable} />
      );
    case "stroke":
      return (
        <div className="grid min-w-0 grid-cols-[1fr_56px] gap-1">
          <ColorField
            targets={targets}
            member="stroke_color"
            value={v.color}
            state={row.source}
            editable={editable}
          />
          <NumberField
            targets={targets}
            member="stroke_width"
            step={1}
            value={v.width}
            state={row.source}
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
            options={v.options}
            editable={editable}
          />
          <NumberField targets={targets} member={`${row.member}_size`} step={1} value={v.size} editable={editable} />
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
              step={row.step}
              testId={`field-${row.member}-${i}`}
              value={v.value[i]}
              state={row.source}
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

/** Binds x, y or both to another element's edge: pick it on the canvas, keeping where this one is. */
function startBindPick(id: string, member: "x" | "y" | "pos") {
  useEditor.setState({
    pick: {
      onPick: (reference) => {
        const target = reference === "slide" ? "slide" : reference.split(".")[0];
        panelEdit([id], { type: "bind_to", member, to: target });
      },
    },
  });
  send({ type: "pick_mode", on: true });
}

/**
 * The property grid (mock 8a): `12px | 52px | 1fr`, a source glyph, a label that opens the row's
 * menu, and the value, with a divider between sections (feature 019).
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
  // The member whose menu is open, if any.
  const [open, setOpen] = useState<string | null>(null);
  // Picking an element ends with the grid, so the canvas goes back to selecting.
  useEffect(
    () => () => {
      if (useEditor.getState().pick) {
        useEditor.setState({ pick: null });
        send({ type: "pick_mode", on: false });
      }
    },
    [],
  );
  const navigate = (row: PropertyRow, nav: Navigation, member: string) => {
    const at = id ?? targets[0];
    switch (nav) {
      case "prev-key":
      case "next-key":
        send({ type: "go_property_key", id: at, member, forward: nav === "next-key" });
        break;
      case "select-source":
        if (row.binding?.source) send({ type: "select", ids: [row.binding.source] });
        break;
      case "set-expression":
        focusField(row.member, "=");
        break;
      case "edit-expression":
        focusField(row.member);
        break;
      case "bind":
        if (id) startBindPick(id, row.member === "y" ? "y" : "x");
        break;
      case "bind-pos":
        if (id) startBindPick(id, "pos");
        break;
    }
  };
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
        const editable = row.editable && !readOnly;
        const items = rowActions(row, {
          editable,
          multi: targets.length > 1,
          boundPairY: row.member === "y" && row.binding?.key === "pos",
        });
        return (
          <Fragment key={row.member}>
            {divider && <div className="col-span-3 h-px bg-divider" />}
            <div className="contents" data-member={row.member} data-state={row.state} data-source={row.source}>
              <span className="pt-[6px]">
                <SourceGlyph source={row.source} id={id} member={row.member} />
              </span>
              <span className="flex h-[24px] items-center truncate text-neutral-400">
                <RowMenu
                  targets={targets}
                  row={row}
                  items={items}
                  open={open === row.member}
                  onOpenChange={(next) => setOpen(next ? row.member : null)}
                  onNav={(nav, member) => navigate(row, nav, member)}
                />
              </span>
              {/* Alt+Enter or the menu key opens the row's menu from the field (FR-017). */}
              <div
                className="min-w-0"
                onKeyDownCapture={(event) => {
                  if (items.length === 0) return;
                  if ((event.key === "Enter" && event.altKey) || event.key === "ContextMenu") {
                    event.preventDefault();
                    event.stopPropagation();
                    setOpen(row.member);
                  }
                }}
              >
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
            </div>
          </Fragment>
        );
      })}
      {extra}
    </div>
  );
}

export { formatNumber };
