import { LinkIcon } from "@phosphor-icons/react";
import type { BindingView } from "../../connection/generated/BindingView";
import { panelEdit } from "../usePanelEdit";
import { useTextCommit, FieldNote, INPUT, inputBorder } from "./Field";
import { describeError, expressionOf, useExpressionCheck } from "./expression";

/**
 * A property bound to an expression (feature 017): the expression text instead of a value, with
 * the value it gives as a hint, the failure if it fails, and an Unbind button that stores the
 * current value. Typing a new expression commits on Enter.
 */
export function BoundField({
  targets,
  binding,
  valueText,
  editable,
}: {
  targets: string[];
  binding: BindingView;
  /** The value now, shown beside the expression. */
  valueText: string;
  editable: boolean;
}) {
  const shown = `= ${binding.text}`;
  const { state, dispatch, text, commit, onKeyDown } = useTextCommit(
    targets,
    (typed) => ({ type: "expression", own: binding.key, text: expressionOf(typed.includes("=") ? typed : `=${typed}`) }),
    shown,
  );
  const typed = state.text !== null ? expressionOf(text.includes("=") ? text : `=${text}`) : null;
  const checked = useExpressionCheck(targets.length === 1 ? targets[0] : null, binding.key, typed);
  const problem = state.error ?? (checked ? describeError(checked) : null);
  return (
    <div className="flex min-w-0 flex-col gap-[2px]" data-testid={`bound-${binding.key}`}>
      <div className="flex min-w-0 items-center gap-1">
        <LinkIcon size={12} className="shrink-0 text-accent-300" aria-hidden />
        <input
          data-testid={`expression-${binding.key}`}
          aria-label={binding.key}
          readOnly={!editable}
          value={text}
          title={binding.error ?? binding.text}
          className={`${INPUT} font-mono ${inputBorder(problem ?? binding.error, undefined)}`}
          onChange={(event) => dispatch({ type: "type", text: event.target.value })}
          onBlur={commit}
          onKeyDown={onKeyDown}
        />
        <span data-testid={`value-${binding.key}`} className="shrink-0 text-[11px] text-neutral-500">
          {valueText}
        </span>
        {editable && (
          <button
            type="button"
            data-testid={`unbind-${binding.key}`}
            className="btn btn-ghost"
            style={{ height: 20, padding: "0 4px", fontSize: 11 }}
            onClick={() => panelEdit(targets, { type: "unbind", member: binding.key })}
          >
            Unbind
          </button>
        )}
      </div>
      <FieldNote error={problem} hint={binding.error ? `using the fallback: ${binding.error}` : null} />
    </div>
  );
}
