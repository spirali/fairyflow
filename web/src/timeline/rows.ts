/** The timeline's rows (feature 013, US4): one header per element, its property tracks,
 * and one summary row for a group collapsed in the element tree. Pure view state. */

import type { KeyPickRow } from "../connection/generated/KeyPickRow";
import type { TrackRow } from "../connection/generated/TrackRow";
import type { TreeRow } from "../connection/generated/TreeRow";

export interface HeaderRow {
  kind: "header";
  element: string;
  label: string;
  /** The element's kind, for its icon. */
  elementKind: string;
  depth: number;
  /** Every key time on the tracks the row covers, without repeats, in order. */
  times: number[];
  /** Its tracks are hidden: a collapsed header, or a group collapsed in the tree. */
  folded: boolean;
  /** A group collapsed in the tree, covering its descendants too. */
  group: boolean;
  /** How many tracks the row covers. */
  trackCount: number;
  /** The tracks the row covers, for picking every key under its band. */
  tracks: TrackRow[];
}

export interface PropertyRow {
  kind: "track";
  row: TrackRow;
  depth: number;
}

export type TimelineRow = HeaderRow | PropertyRow;

function header(tree: TreeRow, depth: number, tracks: TrackRow[], folded: boolean, group: boolean): HeaderRow {
  const times = [...new Set(tracks.flatMap((t) => t.keys.map((k) => k.at)))].sort((a, b) => a - b);
  return {
    kind: "header",
    element: tree.id,
    label: tree.name ?? tree.id,
    elementKind: tree.kind,
    depth,
    times,
    folded,
    group,
    trackCount: tracks.length,
    tracks,
  };
}

/** Rows in tree order: the server's track rows, grouped and folded as the tree and the
 * timeline's own folds say. */
export function buildRows(
  tracks: TrackRow[],
  tree: TreeRow[],
  treeCollapsed: ReadonlySet<string>,
  tracksFolded: ReadonlySet<string>,
): TimelineRow[] {
  const byElement = new Map<string, TrackRow[]>();
  for (const track of tracks) {
    const list = byElement.get(track.element) ?? [];
    list.push(track);
    byElement.set(track.element, list);
  }
  const subtree = (node: TreeRow): TrackRow[] => [
    ...(byElement.get(node.id) ?? []),
    ...node.children.flatMap(subtree),
  ];
  const rows: TimelineRow[] = [];
  const walk = (node: TreeRow, depth: number) => {
    if (node.children.length > 0 && treeCollapsed.has(node.id)) {
      const covered = subtree(node);
      if (covered.length > 0) rows.push(header(node, depth, covered, true, true));
      return;
    }
    const own = byElement.get(node.id) ?? [];
    if (own.length > 0) {
      const folded = tracksFolded.has(node.id);
      rows.push(header(node, depth, own, folded, false));
      if (!folded) for (const row of own) rows.push({ kind: "track", row, depth: depth + 1 });
    }
    for (const child of node.children) walk(child, depth + 1);
  };
  // The slide's own keyed variables come first (feature 017).
  const slideTracks = byElement.get("slide0") ?? [];
  if (slideTracks.length > 0) {
    const slide = { id: "slide0", name: "slide", kind: "group", children: [] } as unknown as TreeRow;
    const folded = tracksFolded.has("slide0");
    rows.push(header(slide, 0, slideTracks, folded, false));
    if (!folded) for (const row of slideTracks) rows.push({ kind: "track", row, depth: 1 });
  }
  for (const node of tree) walk(node, 0);
  return rows;
}

/** The time span of a folded row's band, or `null` without keys. */
export function bandOf(row: HeaderRow): [number, number] | null {
  if (row.times.length === 0) return null;
  return [row.times[0], row.times[row.times.length - 1]];
}

/** Every key a header row covers, as picks in `segment`. */
export function coveredPicks(row: HeaderRow, segment: string): KeyPickRow[] {
  return row.tracks.flatMap((t) =>
    t.keys.map((k) => ({ element: t.element, property: t.property, segment, at: k.at })),
  );
}
