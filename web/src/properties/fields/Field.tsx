import { type KeyboardEvent, type ReactNode, useRef } from "react";
import { send } from "../../connection/client";
import type { Change } from "../../connection/generated/Change";
import type { EditValue } from "../../connection/generated/EditValue";
import { useEditor } from "../../connection/store";
import { panelEdit, useField, useGesture } from "../usePanelEdit";
import { expressionOf, describeError, isExpressionText, useExpressionCheck } from "./expression";
import { parseNumber, stepped } from "./format";

/** The line under a field: the console's error, or a hint. */
export function FieldNote({ error, hint }: { error: string | null; hint: string | null }) {
  if (error)
    return (
      <div data-testid="field-error" role="alert" className="text-[11px] text-danger">
        {error}
      </div>
    );
  if (hint)
    return (
      <div data-testid="field-hint" className="text-[11px] text-neutral-500">
        {hint}
      </div>
    );
  return null;
}

export const INPUT =
  "h-[24px] w-full min-w-0 rounded-sm border bg-bg px-[6px] text-[12px] text-neutral-100 outline-none focus:border-accent";

/** The border of a field: red for a problem, tinted for an expression, accent for keys. */
export function inputBorder(error: string | null, state?: string): string {
  if (error) return "border-danger";
  if (state === "bound") return "border-bound-700";
  if (state === "bound_error") return "border-danger";
  if (state === "on_key") return "border-accent-600";
  if (state === "interpolated") return "border-dashed border-accent-700";
  return "border-divider";
}

/** Commits on Enter and on leaving the field, discards on Escape (FR-005). */
export function useTextCommit(
  targets: string[],
  toChange: (text: string) => Change | null,
  display: string,
) {
  const [state, dispatch] = useField();
  const text = state.text ?? display;
  const commit = () => {
    if (state.text === null || state.text === display) {
      if (state.text !== null) dispatch({ type: "escape" });
      return;
    }
    const change = toChange(state.text);
    if (!change) return;
    dispatch({ type: "commit", request: panelEdit(targets, change) });
  };
  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === "Enter") {
      event.preventDefault();
      commit();
    }
    if (event.key === "Escape") {
      event.preventDefault();
      if (state.text === null) {
        // A second Escape returns the keyboard to the canvas (R-13).
        event.currentTarget.blur();
        useEditor.getState().setFocusArea("canvas");
      }
      dispatch({ type: "escape" });
    }
  };
  return { state, dispatch, text, commit, onKeyDown };
}

/**
 * A number field: typed values and Up/Down steps (Shift ×10) preview live and commit once
 * (FR-005, research R-02). Typing in an animated property asks for the edit's hint, such as
 * "shifts all 3 keyframes +22"; typing `= expression` shows what it would give.
 */
export function NumberField({
  targets,
  member,
  value,
  state: rowState,
  editable = true,
  label,
  placeholder,
  toValue = (v) => v,
  hint,
  testId,
  commitMember,
  step,
}: {
  targets: string[];
  /** The test name; also the member set, unless `commitMember` is given. */
  member: string;
  /** How far one arrow-key press moves the value; Shift makes it ten times as far. */
  step: number;
  commitMember?: string;
  value: number | null;
  state?: string;
  editable?: boolean;
  /** A caption beside the field, such as `fx`. */
  label?: ReactNode;
  placeholder?: string;
  /** The value sent for a typed number (for example a pair with one part changed). */
  toValue?: (v: number) => EditValue;
  hint?: string | null;
  testId?: string;
}) {
  const display = value === null ? "" : String(value);
  const target = commitMember ?? member;
  const { state, dispatch, text, commit, onKeyDown } = useTextCommit(
    targets,
    (typed) => {
      if (isExpressionText(typed)) return { type: "expression", own: target, text: expressionOf(typed) };
      const number = parseNumber(typed);
      return { type: "set", member: target, value: number === null ? typed : toValue(number) };
    },
    display,
  );
  const gesture = useGesture(targets, target, (request) => dispatch({ type: "commit", request }));
  const editHint = useEditor((s) => s.editHint);
  const focused = useRef(false);
  const preview = useRef<ReturnType<typeof setTimeout> | null>(null);
  const current = () => parseNumber(text) ?? value ?? 0;
  const typing = isExpressionText(text) ? expressionOf(text) : null;
  const checked = useExpressionCheck(targets[0] ?? null, target, typing, targets.slice(1));
  // A problem found while typing only marks the field (red border, message on hover), after a
  // pause; the message line is for what a commit refused, so the rows below do not jump.
  const typingProblem = checked.error ? describeError(checked.error) : null;
  const problem = state.error ?? typingProblem;
  const result = typing !== null && !problem && checked.value !== null ? `→ ${checked.value}` : null;

  const nudge = (count: number) => {
    const next = stepped(current(), step, count);
    dispatch({ type: "type", text: String(next) });
    gesture.update(toValue(next));
  };

  const askHint = (typed: string) => {
    const number = parseNumber(typed);
    if (number === null || (rowState !== "on_key" && rowState !== "interpolated")) return;
    if (preview.current) clearTimeout(preview.current);
    preview.current = setTimeout(
      () => send({ type: "property_preview", targets, member: target, value: toValue(number) }),
      100,
    );
  };

  return (
    <div className="flex min-w-0 flex-col gap-[2px]">
      <div className="flex min-w-0 items-center gap-1">
        {label && <span className="select-none text-neutral-400">{label}</span>}
        <input
          data-testid={testId ?? `field-${member}`}
          inputMode="decimal"
          readOnly={!editable}
          aria-label={member}
          placeholder={placeholder}
          value={text}
          title={typingProblem ?? undefined}
          className={`${INPUT} ${inputBorder(problem, rowState)} ${editable ? "" : "text-neutral-400"} ${typing !== null ? "font-mono" : ""}`}
          onFocus={() => (focused.current = true)}
          onChange={(event) => {
            dispatch({ type: "type", text: event.target.value });
            askHint(event.target.value);
          }}
          onBlur={() => {
            focused.current = false;
            if (gesture.active.current) gesture.end();
            else commit();
          }}
          onKeyDown={(event) => {
            if (!editable) return;
            if (event.key === "ArrowUp" || event.key === "ArrowDown") {
              event.preventDefault();
              nudge((event.key === "ArrowUp" ? 1 : -1) * (event.shiftKey ? 10 : 1));
              return;
            }
            if (event.key === "Escape" && gesture.active.current) {
              gesture.cancel();
            }
            onKeyDown(event);
          }}
          onKeyUp={(event) => {
            if (event.key === "ArrowUp" || event.key === "ArrowDown") gesture.endSoon();
          }}
        />
      </div>
      <FieldNote error={state.error} hint={result ?? (focused.current && editHint ? editHint : (hint ?? null))} />
    </div>
  );
}

/** A plain text field, such as a font or language name. */
export function TextField({
  targets,
  member,
  value,
  placeholder,
  problem = null,
  state: rowState,
  editable = true,
}: {
  targets: string[];
  member: string;
  value: string;
  placeholder?: string;
  /** A problem with the stored value, such as a font that was not found (feature 015). */
  problem?: string | null;
  state?: string;
  editable?: boolean;
}) {
  const { state, dispatch, text, commit, onKeyDown } = useTextCommit(
    targets,
    (typed) => ({ type: "set", member, value: typed.trim() === "" ? null : typed }),
    value,
  );
  return (
    <div className="flex min-w-0 flex-col gap-[2px]">
      <input
        data-testid={`field-${member}`}
        aria-label={member}
        value={text}
        placeholder={placeholder}
        readOnly={!editable}
        className={`${INPUT} ${inputBorder(state.error ?? problem, rowState)} ${editable ? "" : "text-neutral-400"}`}
        onChange={(event) => dispatch({ type: "type", text: event.target.value })}
        onBlur={commit}
        onKeyDown={onKeyDown}
      />
      <FieldNote error={state.error ?? problem} hint={null} />
    </div>
  );
}

/** An on/off switch for an optional property (design addendum). */
export function Switch({
  on,
  label,
  onChange,
  disabled,
}: {
  on: boolean;
  label: string;
  onChange: (on: boolean) => void;
  disabled?: boolean;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={on}
      aria-label={label}
      data-testid={`switch-${label}`}
      disabled={disabled}
      onClick={() => onChange(!on)}
      className={`relative h-[16px] w-[28px] shrink-0 rounded-full border transition-colors ${
        on ? "border-accent bg-accent-700" : "border-divider bg-bg"
      }`}
    >
      <span
        className={`absolute top-[2px] h-[10px] w-[10px] rounded-full ${
          on ? "left-[14px] bg-accent-200" : "left-[2px] bg-neutral-500"
        }`}
      />
    </button>
  );
}

/** A small menu of choices, such as a head style or a theme. */
export function ChoiceField({
  targets,
  member,
  value,
  options,
  editable = true,
  state: rowState,
}: {
  targets: string[];
  member: string;
  /** Empty and not among the options: the selected elements differ. */
  value: string;
  options: string[];
  editable?: boolean;
  state?: string;
}) {
  const [state, dispatch] = useField();
  return (
    <div className="flex min-w-0 flex-col gap-[2px]">
      <select
        data-testid={`field-${member}`}
        aria-label={member}
        disabled={!editable}
        value={value}
        className={`${INPUT} ${inputBorder(state.error, rowState)}`}
        onChange={(event) =>
          dispatch({
            type: "commit",
            request: panelEdit(targets, { type: "set", member, value: event.target.value }),
          })
        }
      >
        {value === "" && !options.includes("") && (
          <option value="" disabled>
            mixed
          </option>
        )}
        {options.map((option) => (
          <option key={option} value={option}>
            {option === "" ? "none" : option}
          </option>
        ))}
      </select>
      <FieldNote error={state.error} hint={null} />
    </div>
  );
}

/**
 * Moves the keyboard into the field of a row, such as after choosing "Set expression…" in its
 * menu. With `initial`, the text is replaced, the way typing would.
 */
export function focusField(member: string, initial?: string, within?: Element | null): void {
  focusInput(`field-${member}`, initial, within) || focusInput(`field-${member}-0`, initial, within);
}

/** Focuses the input with this test ID, replacing its text when `initial` is given. */
export function focusInput(testId: string, initial?: string, within?: Element | null): boolean {
  const input = (within ?? document).querySelector<HTMLInputElement>(`[data-testid="${testId}"]`);
  if (!input) return false;
  input.focus();
  if (initial === undefined) return true;
  const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set;
  set?.call(input, initial);
  input.dispatchEvent(new Event("input", { bubbles: true }));
  return true;
}
