import { ImageIcon } from "@phosphor-icons/react";
import { send } from "../connection/client";
import type { TreeRow } from "../connection/generated/TreeRow";
import { useEditor } from "../connection/store";
import { DANGER, FileStatusText, hasStatus, useFileStatus } from "../elements/FileStatus";
import { programLabel } from "../elements/fileStatus";

function findRow(rows: TreeRow[], id: string): TreeRow | null {
  for (const row of rows) {
    if (row.id === id) return row;
    const found = findRow(row.children, id);
    if (found) return found;
  }
  return null;
}

/** The single selected image element, if that is what is selected. */
export function useSelectedImage(): TreeRow | null {
  return useEditor((s) => {
    if (s.selection.length !== 1) return null;
    const row = findRow(s.tree, s.selection[0]);
    return row?.kind === "image" ? row : null;
  });
}

/** The Properties panel for an image: its file, status and problem. */
export function ImageProperties({ row, embedded = false }: { row: TreeRow; embedded?: boolean }) {
  const file = useFileStatus(row.file);
  return (
    <section
      data-testid="image-properties"
      data-docs-region={embedded ? undefined : "properties"}
      className={
        embedded
          ? "flex min-w-0 flex-col gap-2"
          : "flex min-h-0 min-w-0 flex-col gap-2 border-l border-neutral-800 bg-surface p-[10px]"
      }
    >
      {/* In the panel's Image tab the "file" row above already shows the path (feature 012). */}
      {!embedded && (
        <>
          <header className="flex items-center gap-2">
            <ImageIcon size={14} className="shrink-0 text-neutral-300" />
            <span className="min-w-0 flex-1 truncate text-neutral-200">{row.name ?? row.id}</span>
          </header>
          <div className="truncate text-[11.5px] text-neutral-400" title={row.file ?? ""}>
            {row.file}
          </div>
        </>
      )}
      {row.program && (
        <button
          type="button"
          data-testid="open-in-program"
          className="btn btn-secondary self-start"
          style={{ height: 24, padding: "0 10px", fontSize: 11.5 }}
          onClick={() => send({ type: "open_in_program", id: row.id })}
        >
          Open in {programLabel(row.program)}
        </button>
      )}
      {hasStatus(file) && <FileStatusText file={file} />}
      {file?.problem && (
        <p data-testid="image-problem" className="text-[11.5px]" style={{ color: DANGER }}>
          {file.problem}
        </p>
      )}
    </section>
  );
}
