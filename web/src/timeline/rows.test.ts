import { describe, expect, it } from "vitest";
import type { TrackRow } from "../connection/generated/TrackRow";
import type { TreeRow } from "../connection/generated/TreeRow";
import { bandOf, buildRows, coveredPicks } from "./rows";

const node = (id: string, kind: string, children: TreeRow[] = []): TreeRow => ({
  id,
  name: null,
  kind,
  run: kind === "row" || kind === "column",
  container: kind === "group" || kind === "row" || kind === "column",
  children,
  alive: true,
  locked: false,
  file: null,
  program: null,
});

const track = (element: string, property: string, times: number[], depth = 0): TrackRow => ({
  element,
  label: element,
  property,
  parent: null,
  depth,
  alive: true,
  keys: times.map((at) => ({ at, ease: "linear", value: "0" })),
});

const tree = [node("group1", "group", [node("rect1", "rect"), node("rect2", "rect")]), node("text1", "text")];
const tracks = [
  track("rect1", "x", [0, 500], 1),
  track("rect1", "opacity", [500, 1000], 1),
  track("rect2", "x", [200], 1),
  track("text1", "y", [300]),
];

describe("buildRows", () => {
  it("puts a header above each element's tracks, in tree order with indentation", () => {
    const rows = buildRows(tracks, tree, new Set(), new Set());
    expect(rows.map((r) => (r.kind === "header" ? `H ${r.element}` : `T ${r.row.element}.${r.row.property}`))).toEqual([
      "H rect1",
      "T rect1.x",
      "T rect1.opacity",
      "H rect2",
      "T rect2.x",
      "H text1",
      "T text1.y",
    ]);
    expect(rows[0]).toMatchObject({ depth: 1, times: [0, 500, 1000], folded: false });
    expect(rows[1]).toMatchObject({ depth: 2 });
  });

  it("a group collapsed in the tree is one summary row over its descendants", () => {
    const rows = buildRows(tracks, tree, new Set(["group1"]), new Set());
    expect(rows[0]).toMatchObject({ kind: "header", element: "group1", group: true, folded: true, trackCount: 3 });
    expect(rows[0].kind === "header" && rows[0].times).toEqual([0, 200, 500, 1000]);
    expect(rows).toHaveLength(3);
  });

  it("a folded header hides its tracks", () => {
    const rows = buildRows(tracks, tree, new Set(), new Set(["rect1"]));
    expect(rows.filter((r) => r.kind === "track" && r.row.element === "rect1")).toHaveLength(0);
    expect(rows[0]).toMatchObject({ element: "rect1", folded: true });
  });

  it("a band spans the first to the last key, and covers every key", () => {
    const [summary] = buildRows(tracks, tree, new Set(["group1"]), new Set());
    if (summary.kind !== "header") throw new Error("expected a header");
    expect(bandOf(summary)).toEqual([0, 1000]);
    expect(coveredPicks(summary, "s1")).toHaveLength(5);
  });
});

describe("slide camera rows", () => {
  it("lists the camera's tracks first under Slide, before its variables", () => {
    const rows = buildRows(
      [track("slide0", "zoom", [0, 1000], 0), track("slide0", "focus", [0], 0), track("slide0", "vars.progress", [0, 1000], 0)],
      tree,
      new Set(),
      new Set(),
    );
    expect(rows[0]).toMatchObject({ kind: "header", element: "slide0", label: "slide" });
    const names = rows.filter((r) => r.kind === "track").map((r) => (r as { row: { property: string } }).row.property);
    expect(names.slice(0, 3)).toEqual(["zoom", "focus", "vars.progress"]);
  });
});

describe("variable rows", () => {
  it("lists a group's keyed variable under the group and the slide's first", () => {
    const rows = buildRows(
      [track("group1", "vars.hours", [0, 1000], 0), track("slide0", "vars.progress", [0, 1000], 0)],
      tree,
      new Set(),
      new Set(),
    );
    expect(rows[0]).toMatchObject({ kind: "header", element: "slide0", label: "slide" });
    expect(rows[1]).toMatchObject({ kind: "track" });
    const group = rows.findIndex((r) => r.kind === "header" && r.element === "group1");
    expect(rows[group + 1]).toMatchObject({ kind: "track" });
  });
});
