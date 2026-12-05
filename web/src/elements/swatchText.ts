import type { Swatch } from "../connection/generated/Swatch";
import type { SwatchGradient } from "../connection/generated/SwatchGradient";

/** `gradient 90° #ff6347 → #ffd700`; past three stops, the ends and how many there are. */
function gradientText({ angle, stops }: SwatchGradient): string {
  const colors = stops.map(([, color]) => color);
  const shown =
    colors.length > 3 ? `${colors[0]} → … → ${colors[colors.length - 1]} (${colors.length} stops)` : colors.join(" → ");
  return `gradient ${angle}° ${shown}`;
}

/** What a swatch's hover text says (feature 026, contracts/ui.md). */
export function swatchText(swatch: Swatch): string {
  if (swatch.type === "ink") return `color ${swatch.color}`;
  const fill = swatch.gradient
    ? `fill ${gradientText(swatch.gradient)}`
    : swatch.fill
      ? `fill ${swatch.fill}`
      : "no fill";
  const dash = swatch.stroke?.dash.length ? ` dashed ${swatch.stroke.dash.join(" ")}` : "";
  const stroke = swatch.stroke
    ? `stroke ${swatch.stroke.color} ${swatch.stroke.width}px${dash}`
    : "no stroke";
  return `${fill} · ${stroke}`;
}
