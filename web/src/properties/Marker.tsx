import { DropdownMenu } from "radix-ui";
import { useState } from "react";
import { send } from "../connection/client";
import type { RowState } from "../connection/generated/RowState";
import { panelEdit } from "./usePanelEdit";

/** The keyframe marker of design 6a: filled on a key, hollow between keys. */
export function Marker({ state, id, member }: { state: RowState; id: string | null; member: string }) {
  const [menu, setMenu] = useState(false);
  if (state !== "on_key" && state !== "interpolated") return <span />;
  const filled = state === "on_key";
  const diamond = (
    <span
      className={`block h-[7px] w-[7px] rotate-45 ${filled ? "bg-accent" : "border-[1.5px] border-accent"}`}
    />
  );
  if (!id) return <span className="grid place-items-center">{diamond}</span>;
  return (
    <DropdownMenu.Root open={menu} onOpenChange={setMenu} modal={false}>
      <DropdownMenu.Trigger asChild>
        <button
          type="button"
          data-testid={`marker-${member}`}
          data-marker={state}
          aria-label={filled ? "on keyframe: next keyframe" : "interpolated: next keyframe"}
          title={filled ? "on keyframe" : "interpolated"}
          className="grid h-[12px] w-[12px] place-items-center"
          // A click jumps to the next key; right-click opens the menu (FR-012).
          onPointerDown={(event) => event.preventDefault()}
          onClick={() => send({ type: "go_property_key", id, member })}
          onContextMenu={(event) => {
            event.preventDefault();
            setMenu(true);
          }}
        >
          {diamond}
        </button>
      </DropdownMenu.Trigger>
      <DropdownMenu.Portal>
        <DropdownMenu.Content
          side="left"
          className="z-50 rounded-lg bg-surface p-1 text-[12px]"
          style={{ boxShadow: "var(--shadow-md)" }}
        >
          <DropdownMenu.Item
            data-testid={`hold-key-${member}`}
            className="cursor-default rounded-sm px-2 py-1 text-neutral-200 outline-none data-[highlighted]:bg-accent-900"
            onSelect={() => panelEdit([id], { type: "hold_key", member })}
          >
            Hold previous value here
          </DropdownMenu.Item>
          <DropdownMenu.Item
            data-testid={`clear-track-${member}`}
            className="cursor-default rounded-sm px-2 py-1 text-neutral-200 outline-none data-[highlighted]:bg-accent-900"
            onSelect={() => panelEdit([id], { type: "clear_track", member })}
          >
            Clear track
          </DropdownMenu.Item>
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu.Root>
  );
}

