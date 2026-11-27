import { DotsThreeIcon } from "@phosphor-icons/react";
import { DropdownMenu } from "radix-ui";
import { useEffect, useRef, useState } from "react";
import { InlineRename } from "../app/InlineRename";
import { send } from "../connection/client";
import type { StyleSummary } from "../connection/generated/StyleSummary";
import type { StyleView } from "../connection/generated/StyleView";
import { useEditor } from "../connection/store";
import { SwatchSquare } from "../elements/SwatchSlot";
import { PropertyGrid } from "./PropertyGrid";
import { styleTarget } from "./targets";
import { panelEdit, useField } from "./usePanelEdit";

const ITEM =
  "cursor-default rounded-sm px-2 py-1 text-neutral-200 outline-none data-[highlighted]:bg-accent-900 data-[disabled]:text-neutral-500";

/** The groups of a style's properties, in the order shown. */
const GROUPS = ["Fill & stroke", "Shape", "Arrowheads", "Text"];

/** Shows the properties of a style. Editor state: nothing in the document changes. */
function choose(name: string) {
  send({ type: "select_style", name });
}

/** One style in the list, with its look and the menu that renames and deletes it. */
function StyleRow({ style, selected }: { style: StyleSummary; selected: boolean }) {
  const [renaming, setRenaming] = useState(false);
  const [state, dispatch] = useField();
  const name = useRef(style.name);
  const rename = (next: string) => {
    if (next === "" || next === style.name) {
      setRenaming(false);
      dispatch({ type: "escape" });
      return;
    }
    name.current = next;
    dispatch({
      type: "commit",
      request: panelEdit([styleTarget(style.name)], { type: "rename_style", name: next }),
    });
    setRenaming(false);
  };
  const editing = renaming || state.error !== null;
  return (
    <li
      data-style-row={style.name}
      aria-selected={selected}
      className={`flex h-[26px] shrink-0 items-center gap-2 rounded-sm px-1 ${selected ? "bg-accent-900" : "hover:bg-neutral-800"}`}
    >
      <span className="grid h-[16px] w-[16px] shrink-0 place-items-center">
        <SwatchSquare swatch={style.swatch} />
      </span>
      {editing ? (
        <InlineRename
          value={state.error ? name.current : style.name}
          error={state.error ?? undefined}
          onCommit={(text) => rename(text.trim())}
          onCancel={() => {
            setRenaming(false);
            dispatch({ type: "escape" });
          }}
        />
      ) : (
        <button
          type="button"
          className="flex min-w-0 flex-1 items-center gap-2 text-left text-neutral-100"
          onClick={() => choose(style.name)}
        >
          <span className="truncate">{style.name}</span>
          {style.builtin && <span className="text-[10.5px] text-neutral-500">built-in</span>}
        </button>
      )}
      <DropdownMenu.Root modal={false}>
        <DropdownMenu.Trigger
          data-testid={`style-menu-${style.name}`}
          aria-label={`${style.name} actions`}
          className="ml-auto grid h-[20px] w-[20px] shrink-0 place-items-center rounded-sm text-neutral-400 hover:bg-neutral-700"
        >
          <DotsThreeIcon size={14} />
        </DropdownMenu.Trigger>
        <DropdownMenu.Portal>
          <DropdownMenu.Content
            align="end"
            className="z-50 min-w-[120px] rounded-lg bg-surface p-1 text-[12px]"
            style={{ boxShadow: "var(--shadow-md)" }}
            // The rename field keeps the keyboard the menu would take back.
            onCloseAutoFocus={(event) => event.preventDefault()}
          >
            <DropdownMenu.Item
              data-testid="style-rename"
              disabled={style.builtin}
              className={ITEM}
              onSelect={() => setRenaming(true)}
            >
              Rename…
            </DropdownMenu.Item>
            <DropdownMenu.Item
              data-testid="style-delete"
              disabled={style.builtin}
              className={ITEM}
              onSelect={() => panelEdit([styleTarget(style.name)], { type: "delete_style" })}
            >
              Delete
            </DropdownMenu.Item>
          </DropdownMenu.Content>
        </DropdownMenu.Portal>
      </DropdownMenu.Root>
    </li>
  );
}

const count = (n: number, word: string) => `${n} ${word}${n === 1 ? "" : "s"}`;

/** The selected style: its base and chain, its properties by group, and who uses it. */
function StyleDetails({ view }: { view: StyleView }) {
  const targets = [styleTarget(view.name)];
  return (
    <div
      data-testid="style-details"
      data-style={view.name}
      className="flex min-h-0 min-w-0 flex-1 flex-col gap-3 overflow-y-auto border-l border-divider pl-3 pr-1"
    >
      <div className="flex flex-col gap-[6px]">
        <PropertyGrid key={`${view.name}-base`} targets={targets} rows={[view.base]} readOnly={view.read_only} />
        <p data-testid="style-chain" className="m-0 text-[11.5px] text-neutral-400">
          {view.chain.join(" ← ")}
        </p>
      </div>
      {GROUPS.map((group) => (
        <section key={group} className="flex flex-col gap-[6px] border-t border-divider pt-3">
          <h3 className="m-0 text-[11px] font-normal tracking-[.06em] text-neutral-400 uppercase">{group}</h3>
          <PropertyGrid
            key={`${view.name}-${group}`}
            targets={targets}
            rows={view.rows.filter((row) => row.section === group)}
            readOnly={view.read_only}
          />
        </section>
      ))}
      <p data-testid="style-users" className="m-0 border-t border-divider pt-3 text-[11.5px] text-neutral-500">
        Used by {count(view.users, "element")} in {count(view.scenes, "scene")}
      </p>
    </div>
  );
}

/** What the Styles window shows (feature 028, contracts/panel.md): the styles, and one to edit. */
export function StylesView() {
  const styles = useEditor((s) => s.styles);
  const view = useEditor((s) => s.styleView);
  // Opened with nothing chosen: the first style.
  useEffect(() => {
    if (!view && styles.length > 0) choose(styles[0].name);
  }, [view === null, styles.length === 0]);
  return (
    <div data-testid="styles-view" className="flex min-h-0 min-w-0 gap-3 text-[12px]">
      <ul
        data-testid="style-list"
        className="m-0 flex w-[180px] shrink-0 list-none flex-col gap-[2px] overflow-y-auto p-0"
      >
        {styles.map((style) => (
          <StyleRow key={style.name} style={style} selected={view?.name === style.name} />
        ))}
      </ul>
      {view && <StyleDetails view={view} />}
    </div>
  );
}
