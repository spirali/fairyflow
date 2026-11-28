import { memo } from "react";
import { DropdownMenu } from "radix-ui";
import { useEditor } from "../connection/store";
import { actions } from "./actions";

/** The actions of the Ctrl+G menu, in order (contracts/ui.md "Ctrl+G menu"). */
const MENU = ["group", "wrap.column", "wrap.row", "grid"];

/**
 * The Ctrl+G menu at the selection's top-right corner (design addendum "Ctrl+G menu"). Placed
 * by the overlay, in slide percentages.
 */
function GroupMenuView({ width, height }: { width: number; height: number }) {
  // The menu reads the whole store, which changes on every frame, so it is mounted only while
  // open (feature 024, FR-009a).
  const open = useEditor((s) => s.groupMenuOpen);
  return open ? <GroupMenuBody width={width} height={height} /> : null;
}

function GroupMenuBody({ width, height }: { width: number; height: number }) {
  const state = useEditor();
  const bounds = state.geometry?.bounds ?? [];
  const right = bounds.length ? Math.max(...bounds.map((b) => b.x + b.w)) : width / 2;
  const top = bounds.length ? Math.min(...bounds.map((b) => b.y)) : height / 2;
  const items = MENU.flatMap((id) => actions().filter((a) => a.id === id));
  const close = () => useEditor.setState({ groupMenuOpen: false });
  return (
    <DropdownMenu.Root open onOpenChange={(next) => !next && close()}>
      <DropdownMenu.Trigger asChild>
        <span
          className="pointer-events-none absolute h-0 w-0"
          style={{ left: `${(right / width) * 100}%`, top: `${(top / height) * 100}%` }}
        />
      </DropdownMenu.Trigger>
      <DropdownMenu.Portal>
        <DropdownMenu.Content
          data-testid="group-menu"
          align="start"
          // The tree may take focus back as the selection's view updates; only Escape or a
          // click outside closes the menu.
          onFocusOutside={(event) => event.preventDefault()}
          // Portal events still bubble through React to the slide's pointer handlers.
          onPointerDown={(event) => event.stopPropagation()}
          onPointerUp={(event) => event.stopPropagation()}
          onMouseDown={(event) => event.stopPropagation()}
          onDoubleClick={(event) => event.stopPropagation()}
          className="z-40 w-[200px] rounded-[8px] bg-surface p-1 text-[12px]"
          style={{ boxShadow: "var(--shadow-lg)" }}
        >
          {items.map((item) => {
            const enabled = item.enabled(state);
            const IconType = item.icon;
            return (
              <DropdownMenu.Item
                key={item.id}
                data-action={item.id}
                disabled={enabled !== true}
                title={enabled === true ? undefined : enabled}
                onSelect={() => {
                  close();
                  item.run();
                }}
                className="flex h-[26px] cursor-default items-center gap-2 rounded-sm px-2 text-neutral-200 outline-none data-[disabled]:text-neutral-600 data-[highlighted]:bg-neutral-800"
              >
                <IconType size={14} />
                <span className="flex-1">{item.label}</span>
                <span className="font-mono text-[10.5px] text-neutral-500">{item.consoleName}</span>
              </DropdownMenu.Item>
            );
          })}
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu.Root>
  );
}

/** Drawn again only when its props change: the overlay is resent with every frame. */
export const GroupMenu = memo(GroupMenuView);
