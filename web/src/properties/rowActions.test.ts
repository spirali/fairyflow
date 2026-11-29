import { describe, expect, it } from "vitest";
import type { PropertyRow } from "../connection/generated/PropertyRow";
import type { RowSource } from "../connection/generated/RowSource";
import { type MenuAction, type MenuItem, type MenuPart, rowActions } from "./rowActions";

function row(over: Partial<PropertyRow> = {}): PropertyRow {
  return {
    member: "x",
    label: "x",
    section: "position",
    tab: "position",
    value: { type: "number", value: 10 },
    state: "static",
    keys: 0,
    hint: null,
    editable: true,
    optional: false,
    problem: null,
    binding: null,
    source: "static",
    parts: [],
    keyable: true,
    bindable: true,
    automatic: false,
    step: 1,
    size_mode: null,
    bound_value: null,
    any_bound: false,
    sources: ["static"],
    ...over,
  } as PropertyRow;
}

const ctx = { editable: true, multi: false, boundPairY: false };
const ids = (items: MenuItem[]) => items.map((item) => item.id);

describe("rowActions", () => {
  it("offers a first key, an expression and binding on a static x", () => {
    expect(ids(rowActions(row(), ctx))).toEqual(["add-key", "set-expression", "bind", "bind-pos"]);
    expect(ids(rowActions(row({ member: "w", value: { type: "length", px: 5 } }), ctx))).toEqual([
      "add-key",
      "set-expression",
    ]);
    expect(ids(rowActions(row({ member: "y" }), ctx))).toEqual(["add-key", "set-expression", "bind"]);
  });

  it("offers no key on what cannot be keyed", () => {
    const items = rowActions(row({ member: "w", keyable: false, value: { type: "number", value: 1 } }), ctx);
    expect(ids(items)).toEqual(["set-expression"]);
  });

  it("offers the key actions on a key and between keys", () => {
    const keyed = ["hold", "prev-key", "next-key", "clear-track"];
    expect(ids(rowActions(row({ source: "on_key", sources: ["on_key"] }), ctx))).toEqual(["remove-key", ...keyed]);
    const between = rowActions(row({ source: "interpolated", sources: ["interpolated"] }), ctx);
    expect(ids(between)).toEqual(["add-key", ...keyed]);
    expect((between[0] as MenuAction).label).toBe("Add key here");
  });

  it("offers expression actions and never a key on a bound row", () => {
    const binding = { key: "w", text: "a.w / 2", error: null, source: "rect1", note: null, location: null };
    const bound = row({ member: "w", source: "bound", sources: ["bound"], binding, any_bound: true });
    const items = rowActions(bound, ctx);
    expect(ids(items)).toEqual(["edit-expression", "unbind", "select-source"]);
    expect((items[1] as MenuAction).change).toEqual({ type: "unbind", member: "w" });
    const two = { ...binding, source: null };
    expect(ids(rowActions({ ...bound, binding: two, source: "bound_error" }, ctx))).toEqual([
      "edit-expression",
      "unbind",
    ]);
    expect(ids(rowActions(bound, ctx))).not.toContain("add-key");
  });

  it("explains the y of a bound pair and unbinds the pair", () => {
    const binding = { key: "pos", text: "a.pos", error: null, source: null, note: null, location: null };
    const items = rowActions(
      row({ member: "y", source: "bound", sources: ["bound"], binding, any_bound: true }),
      { ...ctx, boundPairY: true },
    );
    expect(ids(items)).toEqual(["bound-with-x", "unbind"]);
    expect((items[0] as MenuAction).disabled).toBe(true);
  });

  it("gives a combined row one submenu per part, built from the part's source", () => {
    const stroke = row({
      member: "stroke",
      value: { type: "stroke", color: "#fff", width: 2 },
      source: "mixed",
      sources: ["mixed"],
      parts: [
        { member: "stroke_color", label: "Colour", source: "static", keyable: true, bindable: false, styled: false, inherited_from: null },
        { member: "stroke_width", label: "Width", source: "on_key", keyable: true, bindable: false, styled: false, inherited_from: null },
      ],
    });
    const items = rowActions(stroke, ctx) as MenuPart[];
    expect(items.map((i) => i.id)).toEqual(["part", "part"]);
    expect(ids(items[0].items)).toEqual(["add-key"]);
    expect(ids(items[1].items)).toContain("remove-key");
    expect(items[1].items[0].member).toBe("stroke_width");
  });

  it("gives a row bound as a whole its own menu, not one per part", () => {
    const binding = { key: "end", text: "a.center", error: null, source: "rect1", note: null, location: null };
    const part = { member: "end", source: "bound" as RowSource, keyable: false, bindable: false, styled: false };
    const items = rowActions(
      row({
        member: "end",
        source: "bound",
        sources: ["bound"],
        binding,
        any_bound: true,
        keyable: false,
        parts: [
          { ...part, label: "x", inherited_from: null },
          { ...part, label: "y", inherited_from: null },
        ],
      }),
      ctx,
    );
    expect(ids(items)).toEqual(["edit-expression", "unbind", "select-source"]);
  });

  it("keeps only what is valid for every source of a selection", () => {
    const mixed = (sources: RowSource[]) => ids(rowActions(row({ source: "mixed", sources, member: "w" }), ctx));
    expect(mixed(["static", "interpolated"])).toEqual(["add-key"]);
    expect(mixed(["on_key", "interpolated"])).toEqual(["hold", "prev-key", "next-key", "clear-track"]);
    expect(mixed(["static", "on_key"])).toEqual([]);
    expect(mixed(["static", "bound"])).toEqual([]);
  });

  it("is empty for a switched-off optional property", () => {
    expect(rowActions(row({ value: { type: "off" } }), ctx)).toEqual([]);
  });

  it("keeps only navigation when the panel is read only", () => {
    const keyed = row({ source: "on_key", sources: ["on_key"] });
    expect(ids(rowActions(keyed, { ...ctx, editable: false }))).toEqual(["prev-key", "next-key"]);
    expect(rowActions(row(), { ...ctx, editable: false })).toEqual([]);
  });
});

describe("make automatic", () => {
  const size = (over: Partial<PropertyRow> = {}) =>
    row({ member: "w", value: { type: "length", px: 300 }, ...over });
  it("is offered where the row says the size may be automatic, unless it is already", () => {
    expect(ids(rowActions(size({ automatic: true }), ctx))).toContain("make-automatic");
    expect(ids(rowActions(size({ automatic: true, state: "automatic" }), ctx))).not.toContain("make-automatic");
    expect(ids(rowActions(size(), ctx))).not.toContain("make-automatic");
  });
});

describe("returning to the style (feature 028)", () => {
  const fill = (over: Partial<PropertyRow> = {}) =>
    row({
      member: "fill",
      value: { type: "color", value: "red" },
      keyable: false,
      bindable: false,
      styled: true,
      ...over,
    });

  it("resets a value set on the element, and offers nothing for an inherited one", () => {
    const [reset] = rowActions(fill(), ctx) as MenuAction[];
    expect([reset.label, reset.change]).toEqual(["Reset to style", { type: "inherit", member: "fill" }]);
    expect(rowActions(fill({ source: "inherited", sources: ["inherited"] }), ctx)).toEqual([]);
    expect(rowActions(fill(), { ...ctx, editable: false })).toEqual([]);
  });

  it("clears a value set in a style", () => {
    expect((rowActions(fill(), { ...ctx, style: true })[0] as MenuAction).label).toBe("Clear");
  });

  it("returns from an off value, and from each part of a combined row on its own", () => {
    expect(ids(rowActions(fill({ value: { type: "off" } }), ctx))).toEqual(["reset"]);
    const part = (member: string, source: RowSource) => ({
      member,
      label: member,
      source,
      keyable: false,
      bindable: false,
      styled: true,
      inherited_from: null,
    });
    const parts = [part("stroke_color", "inherited"), part("stroke_width", "static")];
    const items = rowActions(fill({ member: "stroke", parts }), ctx) as MenuPart[];
    expect(items.map((item) => [item.member, ids(item.items)])).toEqual([["stroke_width", ["reset"]]]);
  });
});
