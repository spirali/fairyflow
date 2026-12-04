import type { PropertyRow } from "../../connection/generated/PropertyRow";
import { Sourced } from "../Sourced";
import { NumberField } from "./Field";

const SIDES = [
  ["clip_left", "L", "left"],
  ["clip_top", "T", "top"],
  ["clip_right", "R", "right"],
  ["clip_bottom", "B", "bottom"],
] as const;

/**
 * The four clip fractions of an element (feature 032): left, top, right and bottom, each a
 * number from 0 to 1 with its own key, animation and binding state, as the parts of a pair.
 */
export function InsetsField({
  targets,
  row,
  editable,
}: {
  targets: string[];
  row: PropertyRow;
  editable: boolean;
}) {
  // Selected elements that differ show empty sides, each still set on its own.
  const v = row.value.type === "insets" ? row.value : null;
  if (!v && row.value.type !== "mixed") return null;
  return (
    <div className="grid min-w-0 grid-cols-4 gap-1" data-testid="field-clip">
      {SIDES.map(([member, label, side]) => {
        const part = row.parts.find((p) => p.member === member);
        const source = part?.source ?? row.source;
        return (
          <Sourced key={member} member={member} source={source} from={part?.inherited_from ?? row.inherited_from}>
            <NumberField
              targets={targets}
              member={member}
              step={row.step}
              label={label}
              testId={`field-${member}`}
              value={v ? v[side] : null}
              placeholder={v ? undefined : "mixed"}
              state={source}
              editable={editable}
            />
          </Sourced>
        );
      })}
    </div>
  );
}
