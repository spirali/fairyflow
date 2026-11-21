import { useEffect, useRef, useState } from "react";
import { send } from "../../connection/client";
import type { ExpressionError } from "../../connection/generated/ExpressionError";
import { useEditor } from "../../connection/store";

let nextCheck = 1;

/** Whether typed field text is an expression: `=` and then the expression. */
export function isExpressionText(text: string): boolean {
  return text.trimStart().startsWith("=");
}

/** The expression typed after the `=`. */
export function expressionOf(text: string): string {
  return text.trimStart().slice(1).trim();
}

/** The message with where the text goes wrong, such as `expected a value (at 9)`. */
export function describeError(error: ExpressionError): string {
  return error.unknown_name ? error.message : `${error.message} (at ${error.start})`;
}

/** What the server said about typed expression text: where it fails, or what it would give. */
export type ExpressionCheck = { error: ExpressionError | null; value: string | null };

const NOTHING: ExpressionCheck = { error: null, value: null };

/**
 * Asks the server whether `text` fits `key` of element `id` while it is typed, and gives the
 * answer for that very text, with the value it would give now (feature 019). `others` are the
 * further targets of a multi-selection. Nothing asked yet gives no error and no value.
 */
/**
 * How long typing must pause before the text is checked. A half-typed name is not a mistake, so
 * the check waits until the author has stopped (the checked text then marks the field, see
 * `BoundField`).
 */
export const CHECK_DELAY_MS = 600;

export function useExpressionCheck(
  id: string | null,
  key: string,
  text: string | null,
  others: string[] = [],
): ExpressionCheck {
  const request = useRef<number | null>(null);
  const answer = useEditor((s) => s.expressionCheck);
  const [asked, setAsked] = useState<string | null>(null);
  const othersKey = others.join(",");
  useEffect(() => {
    if (!id || text === null || text === "") {
      request.current = null;
      setAsked(null);
      return;
    }
    const timer = setTimeout(() => {
      request.current = nextCheck++;
      setAsked(text);
      send({ type: "check_expression", request: request.current, id, key, text, others });
    }, CHECK_DELAY_MS);
    return () => clearTimeout(timer);
  }, [id, key, text, othersKey]);
  if (answer && request.current === answer.request && asked === text)
    return { error: answer.error, value: answer.value };
  return NOTHING;
}
