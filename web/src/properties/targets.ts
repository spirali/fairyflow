import type { PanelTarget } from "../connection/generated/PanelTarget";

const STYLE = "style:";

/** The target of a field in the Styles view: a style instead of elements. */
export const styleTarget = (name: string): string => `${STYLE}${name}`;

export const isStyleTarget = (targets: readonly string[]): boolean => targets[0]?.startsWith(STYLE) ?? false;

/** How a panel message names what it edits. */
export function addressed(targets: string[]): { targets: string[]; target: PanelTarget } {
  if (!isStyleTarget(targets)) return { targets, target: { type: "selection" } };
  return { targets: [], target: { type: "style", name: targets[0].slice(STYLE.length) } };
}
