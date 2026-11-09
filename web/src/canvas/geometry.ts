/** The largest slide size that fits the area with a margin, in CSS pixels. */
export function fitSlide(
  areaWidth: number,
  areaHeight: number,
  resolution: readonly [number, number],
  margin = 24,
): { width: number; height: number } {
  const aspect = resolution[0] / resolution[1];
  const availableWidth = Math.max(1, areaWidth - 2 * margin);
  const availableHeight = Math.max(1, areaHeight - 2 * margin);
  const width = Math.min(availableWidth, availableHeight * aspect);
  return { width: Math.round(width), height: Math.round(width / aspect) };
}

/** Converts a position inside the slide's box to logical slide pixels. */
export function toSlide(
  offsetX: number,
  offsetY: number,
  boxWidth: number,
  resolution: readonly [number, number],
): { x: number; y: number } {
  const scale = resolution[0] / boxWidth;
  return { x: offsetX * scale, y: offsetY * scale };
}
