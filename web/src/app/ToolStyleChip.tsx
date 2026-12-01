import { CaretDownIcon } from "@phosphor-icons/react";
import { Popover } from "radix-ui";
import { useState } from "react";
import { send } from "../connection/client";
import type { Tool } from "../connection/generated/Tool";
import { useEditor } from "../connection/store";
import { SwatchSquare } from "../elements/SwatchSlot";

/**
 * The built-in style of what each creation tool makes. A closed pen path uses `shape` unless a
 * style is chosen.
 */
export const BUILTIN_TOOL_STYLES: Partial<Record<Tool, string>> = {
  rect: "shape",
  ellipse: "shape",
  line: "line",
  arrow: "arrow",
  pen: "line",
  text: "text",
  code: "code",
  math: "text",
};

/**
 * The style the active creation tool gives new elements (feature 028, FR-015), shown while
 * nothing is selected. The choice is editor state: nothing in the document changes.
 */
export function ToolStyleChip() {
  const tool = useEditor((s) => s.tool);
  const idle = useEditor((s) => s.selection.length === 0);
  const chosen = useEditor((s) => s.toolStyles[s.tool]);
  const styles = useEditor((s) => s.styles);
  const [open, setOpen] = useState(false);
  const builtin = BUILTIN_TOOL_STYLES[tool];
  if (!builtin || !idle) return null;
  const shown = chosen ?? builtin;
  const choose = (name: string) => {
    setOpen(false);
    send({ type: "tool_style", tool, style: name === builtin ? null : name });
  };
  return (
    <Popover.Root open={open} onOpenChange={setOpen}>
      <Popover.Trigger asChild>
        <button
          type="button"
          data-testid="tool-style-chip"
          title={`Style of new elements: ${shown}`}
          className="flex h-[24px] max-w-[140px] items-center gap-1 self-center rounded-[8px] border border-divider px-2 text-[11.5px] text-neutral-200 hover:bg-neutral-800 data-[state=open]:border-accent"
        >
          <span className="truncate">{shown}</span>
          <CaretDownIcon size={10} className="shrink-0 text-neutral-400" />
        </button>
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content
          sideOffset={6}
          data-testid="tool-style-list"
          className="z-50 flex max-h-[320px] min-w-[160px] flex-col gap-[2px] overflow-y-auto rounded-[10px] bg-surface p-1 text-[12px]"
          style={{ boxShadow: "var(--shadow-md)" }}
        >
          {styles.map((style) => (
            <button
              key={style.name}
              type="button"
              data-testid={`tool-style-${style.name}`}
              aria-pressed={style.name === shown}
              onClick={() => choose(style.name)}
              className={`flex items-center gap-2 rounded-sm px-2 py-[5px] text-left text-neutral-200 hover:bg-neutral-800 ${
                style.name === shown ? "bg-accent-900" : ""
              }`}
            >
              <SwatchSquare swatch={style.swatch} />
              {style.name}
            </button>
          ))}
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
}
