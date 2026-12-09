import { CaretDownIcon, CaretRightIcon } from "@phosphor-icons/react";
import type { ReactNode } from "react";
import { useEditor } from "../connection/store";

/** The key a fold is remembered under: one per element and section. */
export const foldKey = (id: string, section: string) => `${id}:${section}`;

/** Whether a fold is open: as the user last left it, else its default. */
export function foldOpen(folds: Record<string, boolean>, key: string, openByDefault: boolean): boolean {
  return folds[key] ?? openByDefault;
}

/** The folds after toggling one. */
export function toggledFolds(
  folds: Record<string, boolean>,
  key: string,
  openByDefault: boolean,
): Record<string, boolean> {
  return { ...folds, [key]: !foldOpen(folds, key, openByDefault) };
}

/**
 * A section behind a one-line header, such as a group's `Zoom · 2×` (feature 036). The fold is
 * remembered per element while the editor runs.
 */
export function FoldSection({
  id,
  section,
  summary,
  openByDefault,
  children,
}: {
  id: string;
  section: string;
  summary: string;
  openByDefault: boolean;
  children: ReactNode;
}) {
  const key = foldKey(id, section);
  const open = useEditor((s) => foldOpen(s.folds, key, openByDefault));
  const Caret = open ? CaretDownIcon : CaretRightIcon;
  return (
    <div data-testid={`fold-${section}`} className="border-t border-divider pt-2">
      <button
        type="button"
        data-testid={`fold-${section}-header`}
        aria-expanded={open}
        className="flex w-full items-center gap-1 bg-transparent p-0 text-left text-[11.5px] text-neutral-400 hover:text-neutral-200"
        onClick={() => useEditor.setState((s) => ({ folds: toggledFolds(s.folds, key, openByDefault) }))}
      >
        <Caret size={11} />
        <span>{summary}</span>
      </button>
      {open && <div className="mt-2">{children}</div>}
    </div>
  );
}
