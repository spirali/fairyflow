import { panelEdit, useField } from "../usePanelEdit";
import { FieldNote, INPUT, inputBorder, TextField } from "./Field";

/** The preset names, for a selection whose patterns differ and so sends none. */
const PRESET_NAMES = ["solid", "dashed", "dotted", "dash-dot"];

/**
 * A stroke's dash pattern (feature 027): a preset picker beside the typed lengths. The server
 * says which preset a pattern is; "custom" and "mixed" can only be shown, not picked.
 */
export function DashField({
  targets,
  value,
  preset,
  presets = PRESET_NAMES,
  state: rowState,
  editable,
}: {
  targets: string[];
  /** The lengths as typed, such as `12 6`; empty when solid or mixed. */
  value: string;
  preset: string;
  presets?: string[];
  state: string;
  editable: boolean;
}) {
  const [state, dispatch] = useField();
  return (
    <div className="grid min-w-0 grid-cols-[1fr_96px] items-start gap-1">
      <div className="flex min-w-0 flex-col gap-[2px]">
        <select
          data-testid="field-dash-preset"
          aria-label="dash preset"
          disabled={!editable}
          value={preset}
          className={`${INPUT} ${inputBorder(state.error, rowState)}`}
          onChange={(event) =>
            dispatch({
              type: "commit",
              request: panelEdit(targets, { type: "set", member: "dash", value: { preset: event.target.value } }),
            })
          }
        >
          {!presets.includes(preset) && (
            <option value={preset} disabled>
              {preset}
            </option>
          )}
          {presets.map((name) => (
            <option key={name} value={name}>
              {name}
            </option>
          ))}
        </select>
        <FieldNote error={state.error} hint={null} />
      </div>
      <TextField
        targets={targets}
        member="dash"
        value={value}
        placeholder={preset === "mixed" ? "mixed" : "solid"}
        state={rowState}
        editable={editable}
      />
    </div>
  );
}
