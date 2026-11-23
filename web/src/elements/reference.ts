import type { TreeRow } from "../connection/generated/TreeRow";

/**
 * How the console should name an element when it is clicked while typing: its bare name when no
 * other element in the scene has it, else its path from the top (`card.rect1`), as in
 * feature 017 (FR-036). An element nobody named is named by its ID, which the console accepts.
 */
export function shortestReference(tree: TreeRow[], id: string): string {
  const counts = new Map<string, number>();
  let found: string[] | null = null;
  let named = false;
  const walk = (rows: TreeRow[], path: string[]) => {
    for (const row of rows) {
      const name = row.name ?? row.id;
      if (row.name) counts.set(name, (counts.get(name) ?? 0) + 1);
      const here = [...path, name];
      if (row.id === id) {
        found = here;
        named = row.name != null;
      }
      walk(row.children, here);
    }
  };
  walk(tree, []);
  if (!found || !named) return id;
  const path: string[] = found;
  const name = path[path.length - 1];
  return counts.get(name) === 1 ? name : path.join(".");
}
