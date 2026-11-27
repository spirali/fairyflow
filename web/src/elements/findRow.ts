import type { TreeRow } from "../connection/generated/TreeRow";

/** The tree row of the element `id`, if it is there. */
export function findRow(rows: TreeRow[], id: string): TreeRow | null {
  for (const row of rows) {
    if (row.id === id) return row;
    const found = findRow(row.children, id);
    if (found) return found;
  }
  return null;
}
