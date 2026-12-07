import type { Change } from "../connection/generated/Change";
import type { ParamView } from "../connection/generated/ParamView";

/** What a parameter's field shows: its expression with `=`, or its value as the author types it. */
export function paramText(param: ParamView): string {
  if (param.kind === "expr") return `=${param.text ?? ""}`;
  let value: unknown;
  try {
    value = JSON.parse(param.value);
  } catch {
    return param.value;
  }
  if (param.type === "point" && Array.isArray(value)) return value.join(", ");
  if (typeof value === "string") return value;
  return JSON.stringify(value);
}

/** One typed item of a list or a scalar, as JSON for the console, or `undefined` when it is not one. */
function typedValue(type: string, text: string): unknown {
  const trimmed = text.trim();
  switch (type) {
    case "number": {
      const n = Number(trimmed);
      return trimmed === "" || Number.isNaN(n) ? undefined : n;
    }
    case "bool":
      return trimmed === "true" || trimmed === "True" ? true : trimmed === "false" || trimmed === "False" ? false : undefined;
    case "point": {
      const parts = trimmed.replace(/[()[\]]/g, "").split(",").map((p) => Number(p.trim()));
      return parts.length === 2 && parts.every((p) => !Number.isNaN(p)) ? parts : undefined;
    }
    default:
      return text;
  }
}

/**
 * The change typing `text` into a parameter's field makes: `=expression` binds it, a value on a
 * keyed parameter keys it at the playhead, and a value sets it. A list takes one item per line.
 */
export function paramChange(param: ParamView, text: string): Change | null {
  const trimmed = text.trim();
  if (!param.type.startsWith("list:") && trimmed.startsWith("=")) {
    return { type: "param", action: "bind", name: param.name, value: null, text: trimmed.slice(1) };
  }
  let value: unknown;
  if (param.type.startsWith("list:")) {
    const item = param.type.slice(5);
    const items = text.split("\n").filter((line) => line.trim() !== "").map((line) => typedValue(item, line));
    if (items.some((v) => v === undefined)) return null;
    value = items;
  } else {
    value = typedValue(param.type, text);
    if (value === undefined) return null;
  }
  return { type: "param", action: "set", name: param.name, value: JSON.stringify(value), text: null };
}

/** One entry of a parameter's menu: an edit, or moving the keyboard into its field. */
export type ParamAction = {
  id: string;
  label: string;
  change?: Change;
  focus?: "=" | "";
  disabled?: boolean;
  title?: string;
};

/**
 * The name menu of a parameter, with the actions of a variable's (feature 019): keys from the
 * playhead, and expressions. Empty for a list, which is set as a whole, and when it is locked.
 */
export function paramActions(param: ParamView, disabled: boolean): ParamAction[] {
  if (disabled || param.type.startsWith("list:")) return [];
  return [...valueActions(param), ...carryActions(param)];
}

/** Carry the parameter from the previous segment's output of the same name (feature 035). */
function carryActions(param: ParamView): ParamAction[] {
  const edit = (action: string): Change => ({ type: "param", action, name: param.name, value: null, text: null });
  const items: ParamAction[] = [
    param.carry_available
      ? { id: "carry", label: "Carry from previous segment…", change: edit("carry") }
      : {
          id: "carry",
          label: "Carry from previous segment…",
          disabled: true,
          title: `the generator reports no output named ${param.name}`,
        },
  ];
  if (param.carry !== null) items.push({ id: "remove-carry", label: "Remove carry", change: edit("remove_carry") });
  return items;
}

function valueActions(param: ParamView): ParamAction[] {
  const edit = (action: string, value: string | null): Change => ({
    type: "param",
    action,
    name: param.name,
    value,
    text: null,
  });
  const addKey = (label: string) => ({ id: "add-key", label, change: edit("key", null) });
  switch (param.source) {
    case "static":
      return [addKey("Add keyframe here"), { id: "set-expression", label: "Set expression…", focus: "=" }];
    case "on_key":
      return [{ id: "remove-key", label: "Remove key here", change: edit("remove_key", null) }];
    case "interpolated":
      return [addKey("Add key here")];
    case "bound":
    case "bound_error":
      return [
        { id: "edit-expression", label: "Edit expression", focus: "" },
        // Setting the value it gives now replaces the expression.
        { id: "unbind", label: "Unbind", change: edit("set", param.value) },
      ];
    default:
      return [];
  }
}

/** One entry of a choice parameter's dropdown. */
export interface ChoiceOption {
  value: string;
  label: string;
  disabled: boolean;
}

/**
 * The dropdown entries of a choice parameter: the values in order, `""` as "(none)", and a
 * stored value that is no longer allowed as an extra disabled "not allowed" entry.
 */
export function choiceOptions(param: ParamView): ChoiceOption[] {
  const options = param.choices.map((value) => ({
    value,
    label: value === "" ? "(none)" : value,
    disabled: false,
  }));
  if (param.invalid_choice) {
    const stored = paramText(param);
    if (!param.choices.includes(stored)) {
      options.push({ value: stored, label: `${stored} (not allowed)`, disabled: true });
    }
  }
  return options;
}
