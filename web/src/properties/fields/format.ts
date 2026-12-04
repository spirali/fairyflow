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
    case "insets":
      return `(${[value.left, value.top, value.right, value.bottom].map((n) => formatNumber(n)).join(", ")})`;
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

/** A value moved by `count` steps of `step`, rounded to the step's precision. */
export function stepped(value: number, step: number, count: number): number {
  const decimals = step < 1 ? 4 : 2;
  const factor = 10 ** decimals;
  return Math.round((value + step * count) * factor) / factor;
}
