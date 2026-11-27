import type { Swatch } from "../connection/generated/Swatch";

/** What a swatch's hover text says (feature 026, contracts/ui.md). */
export function swatchText(swatch: Swatch): string {
  if (swatch.type === "ink") return `color ${swatch.color}`;
  const fill = swatch.fill ? `fill ${swatch.fill}` : "no fill";
  const dash = swatch.stroke?.dash.length ? ` dashed ${swatch.stroke.dash.join(" ")}` : "";
  const stroke = swatch.stroke
    ? `stroke ${swatch.stroke.color} ${swatch.stroke.width}px${dash}`
    : "no stroke";
  return `${fill} · ${stroke}`;
}
