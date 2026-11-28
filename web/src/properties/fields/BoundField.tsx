import { useRef, useState } from "react";
import { CodeLink } from "../../app/codeLinks";
import type { Change } from "../../connection/generated/Change";
import type { PropertyRow } from "../../connection/generated/PropertyRow";
import { FieldNote, INPUT, inputBorder, useTextCommit } from "./Field";
import { describeError, expressionOf, isExpressionText, useExpressionCheck } from "./expression";
import { displayValue, parseNumber } from "./format";

/**
 * What a bound field sends for typed text: `= expression` binds, anything else is a plain value,
 * which makes the console unbind and store it. Empty text sends nothing.
 */
export function boundCommit(text: string, row: Pick<PropertyRow, "member" | "binding">): Change | null {
  if (isExpressionText(text)) return { type: "expression", own: row.binding?.key ?? row.member, text: expressionOf(text) };
  if (text.trim() === "") return null;
  return { type: "set", member: row.member, value: parseNumber(text) ?? text.trim() };
}

/**
 * A property driven by an expression, as one input, like a spreadsheet cell (feature 019): the
 * tinted value when unfocused, `= expression` when focused, and what the typed expression gives
 * under the field. With several targets it shows the shared value or "mixed", and focusing it
 * shows nothing, because there is no one expression to show.
 */
export function BoundField({
  targets,
  row,
  editable,
}: {
  targets: string[];
  row: PropertyRow;
  editable: boolean;
}) {
  const [focused, setFocused] = useState(false);
  const discard = useRef(false);
  const single = targets.length === 1;
  const shownValue = single ? displayValue(row.value) : (row.bound_value ?? "");
  const shownExpression = single && row.binding ? `= ${row.binding.text}` : "";
  const { state, dispatch, text, commit, onKeyDown } = useTextCommit(
    targets,
    (typed) => boundCommit(typed, row),
    focused ? shownExpression : shownValue,
  );
  const typing = state.text !== null && isExpressionText(text) ? expressionOf(text) : null;
  const checked = useExpressionCheck(targets[0] ?? null, row.binding?.key ?? row.member, typing, targets.slice(1));
  // While typing, a problem only marks the field (red border, message on hover) after a pause.
  // The message line appears only for what a commit refused, so the rows below do not jump.
  const typingProblem = checked.error ? describeError(checked.error) : null;
  const problem = state.error ?? typingProblem;
  const failing = row.source === "bound_error" || row.binding?.error;
  const hint =
    typing !== null && !problem && checked.value !== null
      ? `→ ${checked.value}`
      : row.binding?.error
        ? `using the fallback: ${row.binding.error}`
        : (row.binding?.note ?? null);
  return (
    <div className="flex min-w-0 flex-col gap-[2px]" data-testid={`bound-${row.member}`}>
      <input
        data-testid={`field-${row.member}`}
        aria-label={row.member}
        readOnly={!editable}
        value={text}
        placeholder={single ? undefined : "mixed"}
        title={typingProblem ?? row.binding?.error ?? row.binding?.text}
        className={`${INPUT} ${focused ? "font-mono" : "text-bound"} ${inputBorder(problem, failing ? "bound_error" : "bound")}`}
        onFocus={() => setFocused(true)}
        onChange={(event) => dispatch({ type: "type", text: event.target.value })}
        onBlur={() => {
          if (discard.current) dispatch({ type: "escape" });
          else commit();
          discard.current = false;
          setFocused(false);
        }}
        onKeyDown={(event) => {
          if (event.key === "Escape" && state.text !== null) {
            event.preventDefault();
            discard.current = true;
            event.currentTarget.blur();
            return;
          }
          onKeyDown(event);
        }}
      />
      <FieldNote error={state.error} hint={hint} />
      {row.binding?.error && row.binding.location && (
        <div className="text-[11px] text-neutral-300">
          <CodeLink location={row.binding.location}>
            {row.binding.location.file}:{row.binding.location.line}
          </CodeLink>
        </div>
      )}
    </div>
  );
}
