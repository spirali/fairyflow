import { MinusIcon, PlusIcon } from "@phosphor-icons/react";
import type { EditValue } from "../../connection/generated/EditValue";
import type { GradientStopRow } from "../../connection/generated/GradientStopRow";
import { panelEdit, useField } from "../usePanelEdit";
import { ColorField } from "./ColorField";
import { FieldNote, INPUT, inputBorder, useTextCommit } from "./Field";
import { formatNumber } from "./format";
import { addStop, cssGradient, removeStop, type Stop } from "./gradient";

/**
 * A gradient fill (feature 033): a preview bar, the angle, and the stops, each a color and a
 * position. Every change sends the whole gradient, so it is one console command and one undo step.
 */
export function GradientField({
  targets,
  angle,
  stops,
  state,
  editable = true,
}: {
  targets: string[];
  angle: number;
  stops: GradientStopRow[];
  state?: string;
  editable?: boolean;
}) {
  const [field, dispatch] = useField();
  const typed: Stop[] = stops.map((s) => [s.position, s.color]);
  const whole = (next: Stop[], nextAngle = angle): EditValue => ({ gradient: { angle: nextAngle, stops: next } });
  const withStop = (index: number, stop: Stop) => typed.map((s, i) => (i === index ? stop : s));
  const send = (value: EditValue) =>
    dispatch({ type: "commit", request: panelEdit(targets, { type: "set", member: "fill", value }) });
  return (
    <div className="flex min-w-0 flex-col gap-1" data-testid="gradient-field">
      <div
        data-testid="gradient-preview"
        className="h-[14px] rounded-[3px] border border-divider"
        style={{ background: cssGradient(stops.map((s) => [s.position, s.hex]), 90) }}
      />
      <label className="flex items-center gap-[6px] text-[11px] text-neutral-400">
        angle
        <GradientNumber
          targets={targets}
          name="fill_angle"
          value={angle}
          state={state}
          editable={editable}
          toValue={(a) => whole(typed, a)}
        />
        <span>°</span>
      </label>
      {stops.map((stop, index) => (
        <div
          // Stops have no identity but their place.
          key={index}
          className="grid min-w-0 grid-cols-[1fr_48px_20px] items-start gap-1"
          data-testid={`gradient-stop-${index + 1}`}
        >
          <ColorField
            targets={targets}
            member={`fill_stop_${index + 1}`}
            commitMember="fill"
            value={stop.color}
            state={state}
            editable={editable}
            toValue={(color) => whole(withStop(index, [stop.position, color]))}
          />
          <GradientNumber
            targets={targets}
            name={`fill_stop_${index + 1}_position`}
            value={stop.position}
            state={state}
            editable={editable}
            toValue={(p) => whole(withStop(index, [p, stop.color]))}
          />
          <button
            type="button"
            aria-label={`Remove stop ${index + 1}`}
            disabled={!editable || stops.length <= 1}
            onClick={() => send(whole(removeStop(typed, index)))}
            className="grid h-[20px] w-[20px] place-items-center rounded-sm text-neutral-400 hover:bg-neutral-800 disabled:opacity-40 disabled:hover:bg-transparent"
          >
            <MinusIcon size={11} />
          </button>
        </div>
      ))}
      <button
        type="button"
        disabled={!editable}
        onClick={() => send(whole(addStop(typed)))}
        className="flex h-[20px] items-center gap-1 self-start rounded-sm px-1 text-[11px] text-neutral-400 hover:bg-neutral-800 disabled:opacity-40"
      >
        <PlusIcon size={11} /> Add stop
      </button>
      <FieldNote error={field.error} hint={null} />
    </div>
  );
}

/** A number of the gradient: what is typed is sent as part of the whole gradient. */
function GradientNumber({
  targets,
  name,
  value,
  state: rowState,
  editable,
  toValue,
}: {
  targets: string[];
  name: string;
  value: number;
  state?: string;
  editable: boolean;
  toValue: (n: number) => EditValue;
}) {
  const display = formatNumber(value, 4);
  const { state, dispatch, text, commit, onKeyDown } = useTextCommit(
    targets,
    (typed) => {
      const n = Number(typed.trim());
      return typed.trim() === "" || !Number.isFinite(n) ? null : { type: "set", member: "fill", value: toValue(n) };
    },
    display,
  );
  return (
    <div className="flex min-w-0 flex-col gap-[2px]">
      <input
        data-testid={`field-${name}`}
        aria-label={name}
        readOnly={!editable}
        value={text}
        className={`${INPUT} ${inputBorder(state.error, rowState)} font-mono text-[11px]`}
        onChange={(event) => dispatch({ type: "type", text: event.target.value })}
        onBlur={commit}
        onKeyDown={onKeyDown}
      />
      <FieldNote error={state.error} hint={null} />
    </div>
  );
}
