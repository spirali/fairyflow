import { useEffect, useState } from "react";
import { INPUT } from "./Field";

/** A list parameter's editor: one item per line. Committed when the field loses the keyboard. */
export function ListField({
  testId,
  label,
  value,
  disabled,
  onCommit,
}: {
  testId: string;
  label: string;
  value: string;
  disabled: boolean;
  onCommit: (text: string) => void;
}) {
  const [text, setText] = useState(value);
  useEffect(() => setText(value), [value]);
  return (
    <textarea
      data-testid={testId}
      aria-label={label}
      value={text}
      disabled={disabled}
      rows={Math.min(8, Math.max(2, text.split("\n").length))}
      className={`${INPUT} min-w-0 flex-1 resize-y py-1`}
      onChange={(event) => setText(event.target.value)}
      onBlur={() => {
        if (text !== value) onCommit(text);
      }}
      onKeyDown={(event) => {
        if (event.key === "Escape") {
          event.preventDefault();
          setText(value);
        }
      }}
    />
  );
}
