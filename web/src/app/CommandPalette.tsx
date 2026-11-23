import { Fzf } from "fzf";
import { MagnifyingGlassIcon } from "@phosphor-icons/react";
import { Dialog } from "radix-ui";
import { type KeyboardEvent, useEffect, useMemo, useState } from "react";
import { useEditor } from "../connection/store";
import { type Action, actions, onActionsChanged, searchText } from "./actions";

const SHOWN = 8;

/** Letters of `text` at `positions` in accent, the rest as is. */
function Highlighted({ text, positions }: { text: string; positions: Set<number> }) {
  return (
    <>
      {[...text].map((letter, index) =>
        positions.has(index) ? (
          <span key={index} className="text-accent-300">
            {letter}
          </span>
        ) : (
          letter
        ),
      )}
    </>
  );
}

function useActions(): Action[] {
  const [list, setList] = useState(actions);
  useEffect(() => onActionsChanged(() => setList(actions())), []);
  return list;
}

/** The minimal command palette (Ctrl+K), per design-addendum.md "Command palette". */
export function CommandPalette() {
  // Mounted only while open: the list reads the whole store, which changes on every frame
  // (feature 024, FR-009a).
  const open = useEditor((s) => s.paletteOpen);
  return open ? <PaletteBody /> : null;
}

function PaletteBody() {
  const open = true;
  const state = useEditor();
  const list = useActions();
  const [query, setQuery] = useState("");
  const [highlight, setHighlight] = useState(0);
  const finder = useMemo(() => new Fzf(list, { selector: searchText }), [list]);
  const found = useMemo(
    () =>
      query === ""
        ? list.map((item) => ({ item, positions: new Set<number>() }))
        : finder.find(query).map((r) => ({ item: r.item, positions: r.positions })),
    [finder, list, query],
  );

  const close = () => useEditor.setState({ paletteOpen: false });
  const runAt = (index: number) => {
    const entry = found[index];
    if (!entry || entry.item.enabled(useEditor.getState()) !== true) return;
    close();
    entry.item.run();
  };
  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key === "ArrowDown") setHighlight((h) => Math.min(h + 1, found.length - 1));
    else if (event.key === "ArrowUp") setHighlight((h) => Math.max(h - 1, 0));
    else if (event.key === "Enter") runAt(highlight);
    else return;
    event.preventDefault();
  };

  return (
    <Dialog.Root open={open} onOpenChange={(next) => !next && close()}>
      <Dialog.Portal>
        <Dialog.Content
          data-testid="command-palette"
          aria-describedby={undefined}
          className="fixed top-[18%] left-1/2 z-50 w-[520px] max-w-[calc(100vw-32px)] -translate-x-1/2 overflow-hidden rounded-[14px] bg-surface text-[12px] text-neutral-300"
          style={{ boxShadow: "var(--shadow-lg)" }}
        >
          <Dialog.Title className="sr-only">Commands</Dialog.Title>
          <div className="flex h-[36px] items-center gap-2 px-3">
            <MagnifyingGlassIcon size={14} className="text-neutral-500" />
            <input
              autoFocus
              aria-label="Command"
              placeholder="Type a command"
              value={query}
              onChange={(e) => {
                setQuery(e.target.value);
                setHighlight(0);
              }}
              onKeyDown={onKeyDown}
              className="h-full flex-1 bg-transparent text-neutral-100 outline-none"
            />
          </div>
          <div className="border-t border-divider" />
          <div role="listbox" className="max-h-[240px] overflow-y-auto py-1">
            {found.map(({ item, positions }, index) => {
              const enabled = item.enabled(state);
              const IconType = item.icon;
              const nameLength = item.consoleName.length + 1;
              const labelPositions = new Set(
                [...positions].filter((p) => p >= nameLength).map((p) => p - nameLength),
              );
              const namePositions = new Set([...positions].filter((p) => p < nameLength));
              return (
                <div
                  key={item.id}
                  role="option"
                  aria-selected={index === highlight}
                  aria-disabled={enabled !== true}
                  data-action={item.id}
                  onMouseEnter={() => setHighlight(index)}
                  onClick={() => runAt(index)}
                  className={`flex h-[30px] cursor-default items-center gap-2 px-3 ${
                    index === highlight ? "bg-accent-900" : ""
                  } ${enabled === true ? "" : "text-neutral-600"}`}
                >
                  <IconType size={14} />
                  <span className={enabled === true ? "text-neutral-100" : ""}>
                    <Highlighted text={item.label} positions={labelPositions} />
                  </span>
                  <span className="ml-auto font-mono text-[11px] text-neutral-500">
                    <Highlighted text={item.consoleName} positions={namePositions} />
                  </span>
                  {enabled === true ? (
                    item.shortcut && (
                      <span className="rounded-sm border border-divider px-1 font-mono text-[10.5px] text-neutral-400">
                        {item.shortcut}
                      </span>
                    )
                  ) : (
                    <span className="max-w-[200px] truncate text-[11px]" title={enabled}>
                      {enabled}
                    </span>
                  )}
                </div>
              );
            })}
            {found.length > SHOWN * 4 && <div className="px-3 text-neutral-500">…</div>}
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
