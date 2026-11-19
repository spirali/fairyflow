import type { RowValue } from "../../connection/generated/RowValue";

/** Two decimals, as files store values, with trailing zeros dropped (spec edge case "Rounding"). */
export function formatNumber(value: number, decimals = 2): string {
  const factor = 10 ** decimals;
  const rounded = Math.round(value * factor) / factor;
  return Object.is(rounded, -0) ? "0" : String(rounded);
}

/** The value of a bound row as its field shows it when not focused. */
export function displayValue(value: RowValue): string {
  switch (value.type) {
    case "number":
      return formatNumber(value.value);
    case "length":
      return formatNumber(value.px);
    case "color":
      return value.value;
    case "pair":
      return `(${formatNumber(value.value[0])}, ${formatNumber(value.value[1])})`;
    default:
      return "";
  }
}

/** A typed number, or `null` when the text is not one. */
export function parseNumber(text: string): number | null {
  const trimmed = text.trim();
  if (trimmed === "") return null;
  const value = Number(trimmed);
  return Number.isFinite(value) ? value : null;
}

/** How far one Up/Down press moves a property; Shift makes it ten times as far. */
export function stepFor(member: string): number {
  if (["opacity", "scale", "align", "fx", "fy", "fraction"].includes(member)) return 0.01;
  if (member === "weight") return 100;
  return 1;
}

/** A value moved by `count` steps, rounded to the step's precision. */
export function stepped(value: number, member: string, count: number): number {
  const step = stepFor(member);
  const decimals = step < 1 ? 4 : 2;
  const factor = 10 ** decimals;
  return Math.round((value + step * count) * factor) / factor;
}

/** Colors the console accepts: `#RRGGBB`, `#RRGGBBAA`, `#RGB`, a CSS name or a project color name. */
export function isColorText(text: string): boolean {
  const trimmed = text.trim();
  return (
    /^#([0-9a-fA-F]{3}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})$/.test(trimmed) ||
    /^[a-zA-Z]+$/.test(trimmed) ||
    /^[a-z_][a-z0-9_-]*$/.test(trimmed)
  );
}

/** A length typed into a field: which unit it is, so the unit menu follows the text. */
export function lengthUnit(text: string): "px" | "fill" | "relative" | null {
  const trimmed = text.trim();
  if (trimmed === "fill") return "fill";
  if (/^rel\(\s*-?[\d.]+\s*(,\s*-?[\d.]+\s*)?\)$/.test(trimmed)) return "relative";
  if (parseNumber(trimmed) !== null) return "px";
  return null;
}
