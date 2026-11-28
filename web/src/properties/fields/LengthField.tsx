import type { PropertyRow } from "../../connection/generated/PropertyRow";
import { panelEdit, useField } from "../usePanelEdit";
import { FieldNote, NumberField } from "./Field";
import { formatNumber } from "./format";

/**
 * A width or height in pixels: a number field with steps and live preview. Typing `fill` or
 * `rel(…)` also works, and an empty field makes an image's size automatic again.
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
  const [offerState, dispatchOffer] = useField();
  const member = row.member;
  return (
    <div className="flex min-w-0 flex-col gap-[2px]">
      <NumberField
        targets={targets}
        member={member}
        step={row.step}
        value={row.value.type === "length" ? Number(formatNumber(row.value.px)) : null}
        state={row.state}
        editable={editable}
      />
      <FieldNote error={offerState.error} hint={row.hint} />
      {row.offer && editable && (
        <button
          type="button"
          data-testid={`offer-${row.offer.member}`}
          className="self-start text-[11px] text-accent-200 hover:underline"
          onClick={() =>
            dispatchOffer({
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
