import { Popover } from "radix-ui";
import { useEffect, useRef, useState } from "react";

/** A text field for renaming a row. Enter commits, Esc cancels. An error shows under it until the text changes. */
export function InlineRename({
  value,
  onCommit,
  onCancel,
  error,
}: {
  value: string;
  onCommit: (text: string) => void;
  onCancel: () => void;
  error?: string;
}) {
  const input = useRef<HTMLInputElement>(null);
  const [edited, setEdited] = useState(false);
  useEffect(() => {
    input.current?.focus();
    input.current?.select();
  }, []);
  const field = (
    <input
      ref={input}
      defaultValue={value}
      aria-label="Name"
      className="h-[20px] w-full min-w-0 rounded-sm border border-accent bg-bg px-1 text-neutral-100 outline-none"
      onClick={(event) => event.stopPropagation()}
      onChange={() => setEdited(true)}
      onBlur={onCancel}
      onKeyDown={(event) => {
        if (event.key === "Enter") onCommit(event.currentTarget.value);
        if (event.key === "Escape") onCancel();
      }}
    />
  );
  if (!error) return field;
  return (
    <Popover.Root open={!edited}>
      <Popover.Anchor asChild>{field}</Popover.Anchor>
      <Popover.Portal>
        <Popover.Content
          side="bottom"
          align="start"
          sideOffset={4}
          role="alert"
          data-testid="rename-error"
          // The field keeps the keyboard, so the name can be corrected straight away.
          onOpenAutoFocus={(event) => event.preventDefault()}
          className="pointer-events-none z-50 max-w-[260px] rounded-lg bg-surface px-2 py-1 text-[11.5px]"
          style={{ boxShadow: "var(--shadow-md)", color: "oklch(0.82 0.11 80)" }}
        >
          {error}
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
}
