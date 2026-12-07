import { DropdownMenu } from "radix-ui";
import { useRef, type ReactElement } from "react";

/** One entry of a label menu: an action now, or one that runs once the menu has closed. */
export type LabelMenuItem = {
  id: string;
  label: string;
  /** Runs when the item is chosen. */
  run?: () => void;
  /** Runs after the menu has closed and given focus back, such as moving it into a field. */
  afterClose?: () => void;
  /** The item cannot be chosen; `title` says why. */
  disabled?: boolean;
  title?: string;
};

/**
 * The menu a variable's or parameter's name opens (feature 019): the actions of a property row
 * that apply to it. `testId` names each item.
 */
export function LabelMenu({
  trigger,
  items,
  testId,
}: {
  trigger: ReactElement;
  items: LabelMenuItem[];
  testId: (item: string) => string;
}) {
  const later = useRef<(() => void) | null>(null);
  if (items.length === 0) return trigger;
  return (
    <DropdownMenu.Root modal={false}>
      <DropdownMenu.Trigger asChild>{trigger}</DropdownMenu.Trigger>
      <DropdownMenu.Portal>
        <DropdownMenu.Content
          side="bottom"
          align="start"
          className="z-50 min-w-[160px] rounded-lg bg-surface p-1 text-[12px]"
          style={{ boxShadow: "var(--shadow-md)" }}
          onCloseAutoFocus={(event) => {
            event.preventDefault();
            later.current?.();
            later.current = null;
          }}
        >
          {items.map((item) => (
            <DropdownMenu.Item
              key={item.id}
              data-testid={testId(item.id)}
              disabled={item.disabled}
              title={item.title}
              className="cursor-default rounded-sm px-2 py-1 text-neutral-200 outline-none data-[highlighted]:bg-accent-900"
              onSelect={() => {
                item.run?.();
                later.current = item.afterClose ?? null;
              }}
            >
              {item.label}
            </DropdownMenu.Item>
          ))}
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu.Root>
  );
}
