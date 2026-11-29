import type { Change } from "../connection/generated/Change";
import type { PropertyRow } from "../connection/generated/PropertyRow";
import type { RowSource } from "../connection/generated/RowSource";

/** What choosing a menu item that edits nothing does. */
export type Navigation =
  | "prev-key"
  | "next-key"
  | "select-source"
  | "set-expression"
  | "edit-expression"
  | "bind"
  | "bind-pos";

export type MenuAction = {
  id: string;
  label: string;
  /** The member the item acts on: the row's, or a part's. */
  member: string;
  disabled?: boolean;
  /** A document edit, sent as a panel change. */
  change?: Change;
  /** Or something that edits nothing: moving the playhead, selecting, focusing the field. */
  nav?: Navigation;
};

export type MenuPart = { id: "part"; label: string; member: string; items: MenuAction[] };
export type MenuItem = MenuAction | MenuPart;

export type RowContext = {
  editable: boolean;
  /** More than one element is selected. */
  multi: boolean;
  /** The row is the `y` of a position bound as a pair: its expression is edited on `x`. */
  boundPairY: boolean;
  /** The row edits a style in the Styles view, not elements. */
  style?: boolean;
};

/** What a menu is built from: one source of one value (a row, or one part of a row). */
type Subject = {
  member: string;
  keyable: boolean;
  bindable: boolean;
  /** The row can bind to another element's edge (x and y). */
  canBindTo: boolean;
  binding: PropertyRow["binding"];
};

const KEY_ITEMS = ["prev-key", "next-key"];

function itemsFor(source: RowSource, subject: Subject, ctx: RowContext): MenuAction[] {
  const { member } = subject;
  const act = (id: string, label: string, extra: Partial<MenuAction> = {}): MenuAction => ({
    id,
    label,
    member,
    ...extra,
  });
  const navigation = [
    act("prev-key", "Previous key", { nav: "prev-key" }),
    act("next-key", "Next key", { nav: "next-key" }),
  ];
  const keyed = [
    act("hold", "Hold previous value here", { change: { type: "hold_key", member } }),
    ...navigation,
    act("clear-track", "Clear track", { change: { type: "clear_track", member } }),
  ];
  switch (source) {
    case "inherited":
    case "static": {
      const items: MenuAction[] = [];
      if (subject.keyable) items.push(act("add-key", "Add keyframe here", { change: { type: "add_key", member } }));
      if (subject.bindable) items.push(act("set-expression", "Set expression…", { nav: "set-expression" }));
      if (subject.canBindTo && !ctx.multi) {
        items.push(act("bind", "Bind to element…", { nav: "bind" }));
        if (member === "x") items.push(act("bind-pos", "Bind x & y to element…", { nav: "bind-pos" }));
      }
      return items;
    }
    case "on_key":
      return [act("remove-key", "Remove key here", { change: { type: "remove_key", member } }), ...keyed];
    case "interpolated":
      return [act("add-key", "Add key here", { change: { type: "add_key", member } }), ...keyed];
    case "bound":
    case "bound_error": {
      const binding = subject.binding;
      if (ctx.boundPairY)
        return [
          act("bound-with-x", "Bound with x — edit on x", { disabled: true }),
          act("unbind", "Unbind", { member: "pos", change: { type: "unbind", member: "pos" } }),
        ];
      const items = [act("edit-expression", "Edit expression", { nav: "edit-expression" })];
      items.push(
        act("unbind", "Unbind", binding ? { change: { type: "unbind", member: binding.key } } : { disabled: true }),
      );
      if (binding?.source) items.push(act("select-source", "Select source element", { nav: "select-source" }));
      return items;
    }
    case "mixed":
      return [];
  }
}

/** The items of a row: its own, or for a combined row a submenu for each part that has any. */
function partsOr(
  row: PropertyRow,
  itemsOf: (value: { member: string; styled: boolean; source: RowSource }) => MenuAction[],
): MenuItem[] {
  if (row.parts.length === 0) return itemsOf(row);
  return row.parts.flatMap((part): MenuItem[] => {
    const items = itemsOf(part);
    return items.length > 0 ? [{ id: "part", label: part.label, member: part.member, items }] : [];
  });
}

/** The items valid for every one of `sources`, taken by ID, with the labels of the first. */
function common(sources: RowSource[], subject: Subject, ctx: RowContext): MenuAction[] {
  const lists = sources.map((source) => itemsFor(source, subject, ctx));
  const [first, ...rest] = lists;
  if (!first) return [];
  return first.filter((item) => rest.every((list) => list.some((other) => other.id === item.id)));
}

/**
 * Taking a value from the style again (feature 028): for one set on the element, "Reset to
 * style"; for one set in a style, "Clear".
 */
function resetItems(
  value: { member: string; styled: boolean; source: RowSource },
  ctx: RowContext,
): MenuAction[] {
  if (!ctx.editable || !value.styled || value.source !== "static") return [];
  const { member } = value;
  return [
    { id: "reset", label: ctx.style ? "Clear" : "Reset to style", member, change: { type: "inherit", member } },
  ];
}

/**
 * The menu of a row's label (feature 019, contracts/ui-behavior.md "Menu model"): the actions
 * that change where the value comes from, for the source it has now. An empty list means the
 * label is plain text.
 */
export function rowActions(row: PropertyRow, ctx: RowContext): MenuItem[] {
  // A value that is off offers nothing but returning to the style.
  if (row.value.type === "off") return partsOr(row, (value) => resetItems(value, ctx));
  const canBindTo = (row.member === "x" || row.member === "y") && ctx.editable && !ctx.boundPairY;
  const subject: Subject = {
    member: row.member,
    keyable: row.keyable,
    bindable: row.bindable,
    canBindTo,
    binding: row.binding,
  };
  // One expression on the row itself drives all its parts, so the menu is the row's own.
  const boundWhole = row.binding?.key === row.member;
  let items: MenuItem[];
  if (row.parts.length > 0 && !boundWhole) {
    items = partsOr(row, (value) => {
      const part = row.parts.find((p) => p.member === value.member);
      if (!part) return [];
      const inner = itemsFor(
        part.source,
        { member: part.member, keyable: part.keyable, bindable: part.bindable, canBindTo: false, binding: row.binding },
        ctx,
      );
      return [...inner, ...resetItems(part, ctx)];
    });
  } else if (row.source === "mixed") {
    items = common(row.sources, subject, ctx);
  } else {
    items = [...itemsFor(row.source, subject, ctx), ...resetItems(row, ctx)];
  }
  if (ctx.editable) {
    if (row.automatic && row.state !== "automatic") {
      items.push({
        id: "make-automatic",
        label: "Make automatic",
        member: row.member,
        change: { type: "set", member: row.member, value: null },
      });
    }
    return items;
  }
  // Read only: moving the playhead and selecting move nothing in the document.
  const keep = (item: MenuAction) => KEY_ITEMS.includes(item.id) || item.id === "select-source";
  return items.flatMap((item): MenuItem[] => {
    if (item.id === "part") {
      const inner = (item as MenuPart).items.filter(keep);
      return inner.length > 0 ? [{ ...(item as MenuPart), items: inner }] : [];
    }
    return keep(item as MenuAction) ? [item] : [];
  });
}
