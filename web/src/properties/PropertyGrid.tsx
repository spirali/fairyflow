import { Fragment, type ReactNode, useEffect, useState } from "react";
import { send } from "../connection/client";
import { useEditor } from "../connection/store";
import type { PropertyRow } from "../connection/generated/PropertyRow";
import { BoundField } from "./fields/BoundField";
import { ColorField } from "./fields/ColorField";
import { DashField } from "./fields/DashField";
import { ChoiceField, FieldNote, focusField, NumberField, Switch, TextField } from "./fields/Field";
import { formatNumber } from "./fields/format";
import { GradientField } from "./fields/GradientField";
import { InsetsField } from "./fields/InsetsField";
import { LengthField } from "./fields/LengthField";
import { RefField } from "./fields/RefField";
import { RowMenu } from "./RowMenu";
import { type Navigation, rowActions } from "./rowActions";
import { SourceGlyph } from "./SourceGlyph";
import { Sourced, sourceTitle } from "./Sourced";
import { isStyleTarget } from "./targets";
import { panelEdit } from "./usePanelEdit";

/** One part of a combined row, such as the stroke's color, with its own source. */
function Part({
  row,
  member,
  children,
}: {
  row: PropertyRow;
  member: string;
  children: (source: string) => ReactNode;
}) {
  const part = row.parts.find((p) => p.member === member);
  const source = part?.source ?? row.source;
  return (
    <Sourced member={member} source={source} from={part?.inherited_from ?? row.inherited_from}>
      {children(source)}
    </Sourced>
  );
}

const FILL_MODES = ["none", "solid", "gradient"] as const;

/**
 * The fill row (feature 033): a mode picker, none · solid · gradient, beside the color, or above
 * the gradient's stops.
 */
function FillRow({ targets, row, readOnly }: { targets: string[]; row: PropertyRow; readOnly: boolean }) {
  const mode = row.value.type === "gradient" ? "gradient" : row.value.type === "off" ? "none" : "solid";
  const picker = (
    <select
      aria-label="fill mode"
      data-testid="fill-mode"
      value={mode}
      disabled={readOnly || !row.editable}
      onChange={(event) =>
        panelEdit(targets, { type: "set", member: "fill", value: { mode: event.target.value } })
      }
      className="h-[22px] shrink-0 rounded-sm border border-divider bg-bg px-1 text-[12px] text-neutral-200"
    >
      {FILL_MODES.map((m) => (
        <option key={m} value={m}>
          {m}
        </option>
      ))}
    </select>
  );
  if (mode === "gradient")
    return (
      <div className="flex min-w-0 flex-col gap-1">
        {picker}
        <Value targets={targets} row={row} readOnly={readOnly} />
      </div>
    );
  return (
    <div className="flex min-w-0 items-start gap-[6px]">
      {picker}
      {mode === "solid" && (
        <div className="min-w-0 flex-1">
          <Value targets={targets} row={row} readOnly={readOnly} />
        </div>
      )}
    </div>
  );
}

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
  if (v.type === "length")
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
      if (row.member === "clip") return <InsetsField targets={targets} row={row} editable={editable} />;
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
    case "gradient":
      return <GradientField targets={targets} angle={v.angle} stops={v.stops} state={row.source} editable={editable} />;
    case "stroke":
      return (
        <div className="grid min-w-0 grid-cols-[1fr_56px] gap-1">
          <Part row={row} member="stroke_color">
            {(source) => (
              <ColorField
                targets={targets}
                member="stroke_color"
                value={v.color}
                state={source}
                editable={editable}
              />
            )}
          </Part>
          <Part row={row} member="stroke_width">
            {(source) => (
              <NumberField
                targets={targets}
                member="stroke_width"
                step={1}
                value={v.width}
                state={source}
                editable={editable}
              />
            )}
          </Part>
        </div>
      );
    case "head":
      return (
        <div className="grid min-w-0 grid-cols-[1fr_56px] gap-1">
          <Part row={row} member={row.member}>
            {() => (
              <ChoiceField
                targets={targets}
                member={row.member}
                value={v.style}
                options={v.options}
                editable={editable}
              />
            )}
          </Part>
          <Part row={row} member={`${row.member}_size`}>
            {() => (
              <NumberField targets={targets} member={`${row.member}_size`} step={1} value={v.size} editable={editable} />
            )}
          </Part>
        </div>
      );
    case "text":
      // A formula's problem is something to read, not a field (feature 031).
      if (row.member === "error") return <FieldNote error={row.problem} hint={null} />;
      return (
        <TextField
          targets={targets}
          member={row.member}
          value={v.value}
          problem={row.problem}
          editable={editable}
        />
      );
    case "ref":
      return (
        <RefField
          targets={targets}
          member={row.member}
          value={v.text}
          constants={v.constants}
          state={row.source}
          editable={editable}
          problem={row.problem}
        />
      );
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
    case "insets":
      return <InsetsField targets={targets} row={row} editable={editable} />;
    case "off":
      if (row.member === "pivot") return <span className="text-[12px] text-neutral-500">center</span>;
      if (row.member === "base") return <span className="text-[12px] text-neutral-500">{row.hint}</span>;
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
  const styles = isStyleTarget(targets);
  // The one element shown; a style is none.
  const id = targets.length === 1 && !styles ? targets[0] : null;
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
          style: styles,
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
                // A combined row marks each of its parts instead.
                className={`min-w-0 ${
                  row.source === "inherited" && row.parts.length === 0
                    ? "[&_input]:text-neutral-500 [&_select]:text-neutral-500"
                    : ""
                }`}
                title={row.parts.length === 0 ? sourceTitle(row.source, row.inherited_from) : undefined}
                onKeyDownCapture={(event) => {
                  if (items.length === 0) return;
                  if ((event.key === "Enter" && event.altKey) || event.key === "ContextMenu") {
                    event.preventDefault();
                    event.stopPropagation();
                    setOpen(row.member);
                  }
                }}
              >
                {row.member === "fill" && row.optional && targets.length === 1 ? (
                  <FillRow targets={targets} row={row} readOnly={readOnly} />
                ) : row.optional && targets.length === 1 ? (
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
