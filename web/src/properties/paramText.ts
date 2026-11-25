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
