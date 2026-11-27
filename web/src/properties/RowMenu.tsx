import { DropdownMenu } from "radix-ui";
import { useRef } from "react";
import type { PropertyRow } from "../connection/generated/PropertyRow";
import { focusField } from "./fields/Field";
import type { MenuAction, MenuItem, MenuPart, Navigation } from "./rowActions";
import { panelEdit } from "./usePanelEdit";

const ITEM = "cursor-default rounded-sm px-2 py-1 text-neutral-200 outline-none data-[highlighted]:bg-accent-900 data-[disabled]:text-neutral-500";
const CONTENT = "z-50 min-w-[160px] rounded-lg bg-surface p-1 text-[12px]";

/** Choosing these moves the keyboard into the field, which the menu would take back as it closes. */
const FOCUSING: Navigation[] = ["set-expression", "edit-expression"];

/**
 * A row's label as the trigger of its menu (feature 019): every action that changes where the
 * value comes from. With no actions, the label is plain text.
 */
export function RowMenu({
  targets,
  row,
  items,
  open,
  onOpenChange,
  onNav,
}: {
  targets: string[];
  row: PropertyRow;
  items: MenuItem[];
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onNav: (nav: Navigation, member: string) => void;
}) {
  const later = useRef<(() => void) | null>(null);
  const label = useRef<HTMLButtonElement>(null);
  if (items.length === 0)
    return (
      <span className="truncate" title={row.label}>
        {row.label}
      </span>
    );
  const choose = (item: MenuAction) => {
    if (item.change) panelEdit(targets, item.change);
    else if (item.nav && FOCUSING.includes(item.nav)) {
      const { nav, member } = item;
      later.current = () => onNav(nav, member);
    } else if (item.nav) onNav(item.nav, item.member);
  };
  const render = (item: MenuItem) => {
    if (item.id === "part") {
      const part = item as MenuPart;
      return (
        <DropdownMenu.Sub key={`${part.member}-${part.label}`}>
          <DropdownMenu.SubTrigger data-testid={`menu-part-${part.member}`} className={ITEM}>
            {part.label} ▸
          </DropdownMenu.SubTrigger>
          <DropdownMenu.Portal>
            <DropdownMenu.SubContent className={CONTENT} style={{ boxShadow: "var(--shadow-md)" }}>
              {part.items.map(render)}
            </DropdownMenu.SubContent>
          </DropdownMenu.Portal>
        </DropdownMenu.Sub>
      );
    }
    const action = item as MenuAction;
    return (
      <DropdownMenu.Item
        key={`${action.id}-${action.member}`}
        data-testid={`menu-${action.id}-${action.member}`}
        disabled={action.disabled}
        className={ITEM}
        onSelect={() => choose(action)}
      >
        {action.label}
      </DropdownMenu.Item>
    );
  };
  return (
    <DropdownMenu.Root open={open} onOpenChange={onOpenChange} modal={false}>
      <DropdownMenu.Trigger asChild>
        <button
          ref={label}
          type="button"
          data-testid={`label-${row.member}`}
          title={row.label}
          className="min-w-0 cursor-pointer truncate text-left hover:underline"
        >
          {row.label}
        </button>
      </DropdownMenu.Trigger>
      <DropdownMenu.Portal>
        <DropdownMenu.Content
          side="bottom"
          align="start"
          className={CONTENT}
          style={{ boxShadow: "var(--shadow-md)" }}
          onCloseAutoFocus={(event) => {
            // Back to the field, or wherever the chosen item sends the keyboard.
            event.preventDefault();
            const run = later.current;
            later.current = null;
            if (run) run();
            // The field of this grid: the Styles window has members the panel shows too.
            else focusField(row.member, undefined, label.current?.closest('[data-testid="property-grid"]'));
          }}
        >
          {items.map(render)}
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu.Root>
  );
}
