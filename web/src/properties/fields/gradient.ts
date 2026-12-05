/** Editing gradient stops in the panel (feature 033): `[position, color]` pairs, positions 0..1. */
export type Stop = [number, string];

const round4 = (n: number) => Math.round(n * 10000) / 10000;

/**
 * The stops with one more, at the middle of the largest gap (counting 0 → first and last → 1).
 * The new stop takes the color of the stop before it, or of the first when it goes before it.
 */
export function addStop(stops: Stop[]): Stop[] {
  if (stops.length === 0) return [[0, "#000000"]];
  let best = { gap: stops[0][0], at: 0, pos: stops[0][0] / 2 };
  for (let i = 1; i < stops.length; i++) {
    const gap = stops[i][0] - stops[i - 1][0];
    if (gap > best.gap) best = { gap, at: i, pos: (stops[i - 1][0] + stops[i][0]) / 2 };
  }
  const last = stops[stops.length - 1][0];
  if (1 - last > best.gap) best = { gap: 1 - last, at: stops.length, pos: (last + 1) / 2 };
  const color = stops[Math.max(0, best.at - 1)][1];
  return [...stops.slice(0, best.at), [round4(best.pos), color], ...stops.slice(best.at)];
}

/** The stops without stop `index`; unchanged when it is the only one. */
export function removeStop(stops: Stop[], index: number): Stop[] {
  if (stops.length <= 1) return stops;
  return stops.filter((_, i) => i !== index);
}

/** The CSS of a gradient, in the document's angle convention, which is CSS's. */
export function cssGradient(stops: Stop[], angle: number): string {
  if (stops.length === 1) return stops[0][1];
  const parts = stops.map(([pos, hex]) => `${hex} ${round4(pos * 100)}%`);
  return `linear-gradient(${angle}deg, ${parts.join(", ")})`;
}
