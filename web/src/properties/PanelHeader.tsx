import { PencilSimpleIcon, RectangleIcon } from "@phosphor-icons/react";
import { useState } from "react";
import { InlineRename } from "../app/InlineRename";
import { send } from "../connection/client";
import type { SingleView } from "../connection/generated/SingleView";
import { useEditor } from "../connection/store";
import { KIND_ICONS } from "../elements/ElementTree";

/** The header of mock 8a: kind icon, ID or name, kind label and the rename pencil (FR-001, FR-009). */
export function PanelHeader({ view }: { view: SingleView }) {
  const [renaming, setRenaming] = useState(false);
  const renameError = useEditor((s) =>
    s.renameError?.target === "element" && s.renameError.origin === "panel" && s.renameError.id === view.id
      ? s.renameError
      : null,
  );
  const KindIcon = KIND_ICONS[view.kind] ?? RectangleIcon;
  const editing = renaming || renameError !== null;
  return (
    <header data-testid="panel-header" className="flex min-w-0 items-center gap-2">
      <KindIcon size={14} className="shrink-0 text-accent-300" />
      {editing ? (
        <InlineRename
          value={renameError?.name ?? view.name ?? view.id}
          error={renameError?.message}
          onCommit={(text) => {
            const name = text.trim();
            setRenaming(false);
            if (name === (view.name ?? view.id)) return;
            useEditor.setState({
              pendingRename: { target: "element", id: view.id, name, origin: "panel" },
              renameError: null,
            });
            send({ type: "rename_element", id: view.id, name: name || null });
          }}
          onCancel={() => {
            setRenaming(false);
            useEditor.setState({ renameError: null });
          }}
        />
      ) : (
        <span data-testid="panel-title" className="min-w-0 truncate font-medium text-neutral-100" title={view.id}>
          {view.name ?? view.id}
        </span>
      )}
      <span className="shrink-0 text-[11px] text-neutral-500">{view.kind}</span>
      {!editing && (
        <button
          type="button"
          data-testid="panel-rename"
          aria-label="Rename"
          title="Rename"
          className="ml-auto grid h-6 w-6 shrink-0 place-items-center rounded-sm text-neutral-400 hover:bg-neutral-800"
          onClick={() => setRenaming(true)}
        >
          <PencilSimpleIcon size={13} />
        </button>
      )}
    </header>
  );
}
