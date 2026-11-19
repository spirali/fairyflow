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

/**
 * Asks the server whether `text` fits `key` of element `id` while it is typed, and gives the
 * answer for that very text. `null` means fine, or nothing asked yet.
 */
export function useExpressionCheck(
  id: string | null,
  key: string,
  text: string | null,
): ExpressionError | null {
  const request = useRef<number | null>(null);
  const answer = useEditor((s) => s.expressionCheck);
  const [asked, setAsked] = useState<string | null>(null);
  useEffect(() => {
    if (!id || text === null || text === "") {
      request.current = null;
      setAsked(null);
      return;
    }
    const timer = setTimeout(() => {
      request.current = nextCheck++;
      setAsked(text);
      send({ type: "check_expression", request: request.current, id, key, text });
    }, 80);
    return () => clearTimeout(timer);
  }, [id, key, text]);
  if (answer && request.current === answer.request && asked === text) return answer.error;
  return null;
}
