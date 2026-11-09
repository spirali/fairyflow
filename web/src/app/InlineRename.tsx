import { useEffect, useRef } from "react";

/** A text field for renaming a row. Enter commits, Esc cancels. */
export function InlineRename({
  value,
  onCommit,
  onCancel,
}: {
  value: string;
  onCommit: (text: string) => void;
  onCancel: () => void;
}) {
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => {
    input.current?.focus();
    input.current?.select();
  }, []);
  return (
    <input
      ref={input}
      defaultValue={value}
      aria-label="Name"
      className="h-[20px] w-full min-w-0 rounded-sm border border-accent bg-bg px-1 text-neutral-100 outline-none"
      onClick={(event) => event.stopPropagation()}
      onBlur={onCancel}
      onKeyDown={(event) => {
        if (event.key === "Enter") onCommit(event.currentTarget.value);
        if (event.key === "Escape") onCancel();
      }}
    />
  );
}
