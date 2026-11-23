import { useEffect, useState } from "react";
import type { PropertyRow } from "../../connection/generated/PropertyRow";
import { panelEdit, useField } from "../usePanelEdit";
import { FieldNote, INPUT, inputBorder, NumberField, useTextCommit } from "./Field";
import { expressionOf, isExpressionText } from "./expression";
import { formatNumber, lengthUnit, parseNumber } from "./format";

type Unit = "px" | "fill" | "relative";

/** Which unit a length row is in now. */
export function unitOf(row: PropertyRow): Unit {
  if (row.value.type !== "length") return "px";
  if (row.value.fill) return "fill";
  if (row.value.rel) return "relative";
  return "px";
}

/**
 * A width or height with a unit menu: pixels, fill, or relative with a fraction and an offset
 * (clarification 3, design addendum). Typing `fill` or `rel(0.5, -40)` also works.
 */
export function LengthField({
  targets,
  row,
  editable = true,
}: {
  targets: string[];
  row: PropertyRow;
  editable?: boolean;
}) {
  const [unitState, dispatchUnit] = useField();
  // `fill` is `rel(1)`: choosing "relative" on it changes nothing, so the fraction fields
  // are shown here, starting at 1, until a value is typed.
  const [asRelative, setAsRelative] = useState(false);
  const stored = unitOf(row);
  useEffect(() => {
    if (stored !== "fill") setAsRelative(false);
  }, [stored]);
  const unit = asRelative && stored === "fill" ? "relative" : stored;
  const member = row.member;
  const value = row.value.type === "length" ? row.value : null;
  const units = row.units;
  const menu = units.length > 0 && (
    <select
      data-testid={`unit-${member}`}
      aria-label={`${member} unit`}
      disabled={!editable}
      value={unit}
      onChange={(event) => {
        const next = event.target.value;
        if (next === "relative" && stored === "fill") {
          setAsRelative(true);
          return;
        }
        setAsRelative(false);
        dispatchUnit({
          type: "commit",
          request: panelEdit(targets, { type: "unit", member, unit: next }),
        });
      }}
      className="seg h-[24px] w-[38px] shrink-0 rounded-sm bg-bg px-[2px] text-[11px] text-neutral-300"
    >
      <option value="px">px</option>
      <option value="fill">fill</option>
      <option value="relative">rel</option>
    </select>
  );
  return (
    <div className="flex min-w-0 flex-col gap-[2px]">
      <div className="flex min-w-0 items-center gap-1">
        {unit === "fill" ? (
          <TypedLength targets={targets} member={member} display="fill" editable={editable} accent />
        ) : unit === "relative" && value ? (
          <>
            <NumberField
              targets={targets}
              member="fraction"
              step={0.01}
              commitMember={member}
              testId={`field-${member}-fraction`}
              value={value.rel?.[0] ?? 1}
              editable={editable}
              toValue={(f) => `rel(${f}, ${value.rel?.[1] ?? 0})`}
            />
            <NumberField
              targets={targets}
              member={`${member}-offset`}
              step={1}
              commitMember={member}
              testId={`field-${member}-offset`}
              value={value.rel?.[1] ?? 0}
              editable={editable}
              toValue={(o) => `rel(${value.rel?.[0] ?? 1}, ${o})`}
            />
          </>
        ) : (
          // Pixels: a number field with steps and live preview. Typing `fill` or `rel(…)` here
          // also works, and an empty field makes an image's size automatic again.
          <div className="min-w-0 flex-1">
            <NumberField
              targets={targets}
              member={member}
              step={row.step}
              value={value ? Number(formatNumber(value.px)) : null}
              placeholder={row.value.type === "off" ? "auto" : undefined}
              state={row.state}
              editable={editable && row.value.type !== "off"}
            />
          </div>
        )}
        {menu}
      </div>
      <FieldNote error={unitState.error} hint={row.hint} />
      {row.offer && editable && (
        <button
          type="button"
          data-testid={`offer-${row.offer.member}`}
          className="self-start text-[11px] text-accent-200 hover:underline"
          onClick={() =>
            dispatchUnit({
              type: "commit",
              request: panelEdit(targets, { type: "set", member: row.offer?.member ?? member, value: null }),
            })
          }
        >
          {row.offer.label}
        </button>
      )}
    </div>
  );
}

/** The length typed as text: a number, `fill` or `rel(…)`; empty means automatic again. */
function TypedLength({
  targets,
  member,
  display,
  editable,
  accent,
  state: rowState,
}: {
  targets: string[];
  member: string;
  display: string;
  editable: boolean;
  accent?: boolean;
  state?: string;
}) {
  const { state, dispatch, text, commit, onKeyDown } = useTextCommit(
    targets,
    (typed) => {
      if (isExpressionText(typed)) return { type: "expression", own: member, text: expressionOf(typed) };
      const unit = lengthUnit(typed);
      if (typed.trim() === "") return { type: "set", member, value: null };
      if (unit === "px") return { type: "set", member, value: parseNumber(typed) };
      return { type: "set", member, value: typed.trim() };
    },
    display,
  );
  return (
    <div className="flex min-w-0 flex-1 flex-col gap-[2px]">
      <input
        data-testid={`field-${member}`}
        aria-label={member}
        readOnly={!editable}
        value={text}
        className={`${INPUT} ${inputBorder(state.error, rowState)} ${accent ? "text-accent-200" : ""}`}
        onChange={(event) => dispatch({ type: "type", text: event.target.value })}
        onBlur={commit}
        onKeyDown={onKeyDown}
      />
      <FieldNote error={state.error} hint={null} />
    </div>
  );
}
