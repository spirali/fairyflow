/** The geometry of the segment strip's lifetime bar (feature 026, research R-06). */

import type { Fade } from "../connection/generated/Fade";
import type { LifetimeView } from "../connection/generated/LifetimeView";
import type { Wipe } from "../connection/generated/Wipe";

export const THUMB_WIDTH = 72;
export const THUMB_GAP = 6;
/** A dragged end this close to the window's edge, or past it, scrolls the thumbnails. */
export const EDGE_ZONE = 24;
const PITCH = THUMB_WIDTH + THUMB_GAP;

/** The first and last segments an element is alive in. */
export interface Span {
  from: number;
  to: number;
}

export type Edge = "born" | "dies";

/** The span a lifetime covers in a scene of `count` segments; unset ends are the scene's. */
export function spanOf(view: LifetimeView): Span {
  const from = view.born?.index ?? 0;
  const to = view.dies?.index ?? view.segments.length - 1;
  return { from, to: Math.max(from, to) };
}

/** The segment whose thumbnail, or the gap after it, is at `x`. */
export function segmentAt(x: number, areaLeft: number, windowStart: number, count: number): number {
  const index = windowStart + Math.floor((x - areaLeft) / PITCH);
  return Math.max(0, Math.min(count - 1, index));
}

/** Which way a dragged end at `x` scrolls the window, if at all. */
export function edgeDirection(x: number, areaLeft: number, areaRight: number): -1 | 0 | 1 {
  if (x < areaLeft + EDGE_ZONE) return -1;
  if (x > areaRight - EDGE_ZONE) return 1;
  return 0;
}

/** `span` with one end moved to `index`; it stops at the other end, so it never inverts. */
export function clampSpan(edge: Edge, index: number, span: Span): Span {
  return edge === "born"
    ? { from: Math.min(index, span.to), to: span.to }
    : { from: span.from, to: Math.max(index, span.from) };
}

/** The `set_lifetime` ends of a span: the scene's first and last segments are left unset. */
export function toMessage(span: Span, count: number): { from: number | null; to: number | null } {
  return {
    from: span.from === 0 ? null : span.from,
    to: span.to === count - 1 ? null : span.to,
  };
}

/**
 * The bar's ends in pixels from the first visible thumbnail, and whether the span goes on past
 * either side. A span wholly out of view has no width, at the side it lies on.
 */
export function barGeometry(span: Span, windowStart: number, fits: number) {
  const last = windowStart + fits - 1;
  const edge = fits * PITCH - THUMB_GAP;
  const left = Math.min(Math.max(span.from - windowStart, 0) * PITCH, edge);
  const right = Math.max(Math.min(span.to - windowStart, fits - 1) * PITCH + THUMB_WIDTH, 0);
  return {
    left,
    right: Math.max(left, right),
    continues: { left: span.from < windowStart, right: span.to > last },
  };
}

function fadeText(fade: Fade): string {
  if (fade.type === "seconds") return `${fade.value}s`;
  return fade.type;
}

function wipeText(wipe: Wipe): string {
  if (wipe.kind === "wipe") return `${wipe.direction} ${wipe.seconds}s`;
  return wipe.kind;
}

/** Whether an end of the life fades or wipes, so the bar tapers there. */
export function tapers(view: LifetimeView, side: "in" | "out"): boolean {
  const fade = side === "in" ? view.fade_in : view.fade_out;
  const wipe = side === "in" ? view.wipe_in : view.wipe_out;
  return fade.type !== "none" || wipe.kind !== "none";
}

/**
 * The bar's hover text, e.g. "born seg 2 · dies end of seg 4 · fade in 0.3s · out none", with
 * "· wipe in right 0.3s · out none" after it when the element wipes.
 */
export function lifetimeText(view: LifetimeView): string {
  const { from, to } = spanOf(view);
  const born = from === 0 ? "from the start" : `born seg ${from + 1}`;
  const dies = to === view.segments.length - 1 ? "to the end" : `dies end of seg ${to + 1}`;
  const fades = `fade in ${fadeText(view.fade_in)} · out ${fadeText(view.fade_out)}`;
  const wipes =
    view.wipe_in.kind === "none" && view.wipe_out.kind === "none"
      ? ""
      : ` · wipe in ${wipeText(view.wipe_in)} · out ${wipeText(view.wipe_out)}`;
  return `${born} · ${dies} · ${fades}${wipes}`;
}
