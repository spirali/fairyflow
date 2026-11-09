import { DotsThreeIcon } from "@phosphor-icons/react";
import { DropdownMenu } from "radix-ui";
import { renameRegistry } from "../app/renameRegistry";
import { send } from "../connection/client";
import { useEditor } from "../connection/store";
import { addScene, duplicateScene } from "./commands";

function Item({ label, hint, onSelect }: { label: string; hint: string; onSelect: () => void }) {
  return (
    <DropdownMenu.Item
      onSelect={onSelect}
      className="flex cursor-default items-center justify-between gap-6 rounded-sm px-2 py-1 text-neutral-200 outline-none data-[highlighted]:bg-neutral-800"
    >
      <span>{label}</span>
      <span className="font-mono text-[10.5px] text-neutral-500">{hint}</span>
    </DropdownMenu.Item>
  );
}

export function SceneMenu({ id }: { id: string }) {
  const move = (step: number) => {
    const { scenes } = useEditor.getState();
    const target = scenes.findIndex((s) => s.id === id) + step;
    if (target >= 0 && target < scenes.length) send({ type: "move_scene", id, index: target });
  };
  return (
    <DropdownMenu.Root>
      <DropdownMenu.Trigger
        aria-label="Scene menu"
        className="grid h-[20px] w-[20px] place-items-center rounded-sm text-accent-300 hover:bg-neutral-800"
        onClick={(event) => event.stopPropagation()}
      >
        <DotsThreeIcon size={14} />
      </DropdownMenu.Trigger>
      <DropdownMenu.Portal>
        <DropdownMenu.Content
          align="start"
          className="z-40 rounded-lg bg-surface p-1 text-[12.5px]"
          style={{ boxShadow: "var(--shadow-lg)" }}
        >
          <Item label="New scene after" hint="Ctrl N" onSelect={addScene} />
          <Item label="Duplicate" hint="Ctrl D" onSelect={() => duplicateScene(id)} />
          <Item
            label="Duplicate with history"
            hint="⇧Ctrl D"
            onSelect={() => duplicateScene(id, true)}
          />
          <Item label="Rename" hint="F2" onSelect={() => renameRegistry.scene(id)} />
          <Item label="Move up" hint="Alt ↑" onSelect={() => move(-1)} />
          <Item label="Move down" hint="Alt ↓" onSelect={() => move(1)} />
          <Item label="Delete" hint="Del" onSelect={() => send({ type: "delete_scene", id })} />
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu.Root>
  );
}
