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

/** The resize handles' names, in the order the server sends their points. */
export const RESIZE_HANDLES = ["tl", "t", "tr", "r", "br", "b", "bl", "l"] as const;

/** The index of the handle within `reach` of `point`, the nearest if several are. */
export function handleAt(
  handles: readonly (readonly [number, number])[],
  point: { x: number; y: number },
  reach: number,
): number | null {
  let found: number | null = null;
  let best = reach;
  handles.forEach(([x, y], index) => {
    const distance = Math.hypot(x - point.x, y - point.y);
    if (distance <= best) {
      best = distance;
      found = index;
    }
  });
  return found;
}

/**
 * The resize cursor of a handle: the one whose direction is nearest to the way the handle points
 * from the middle of the box, so a rotated box gets a turned cursor.
 */
export function resizeCursor(handles: readonly (readonly [number, number])[], index: number): string {
  const [tl, br] = [handles[0], handles[4]];
  const center = [(tl[0] + br[0]) / 2, (tl[1] + br[1]) / 2];
  const [x, y] = handles[index];
  // Degrees from 0 to 180: a handle and its opposite share a cursor.
  const angle = ((Math.atan2(y - center[1], x - center[0]) * 180) / Math.PI + 360) % 180;
  const cursors = ["ew-resize", "nwse-resize", "ns-resize", "nesw-resize"];
  return cursors[Math.round(angle / 45) % 4];
}

/** The camera frame the server sends for the flat view (feature 036). */
export interface CameraFrameShape {
  corners: readonly (readonly [number, number])[];
  handle: readonly [number, number];
  label: string;
}

/** The label chip's width in CSS pixels: what the overlay draws, and the server hit-tests. */
export const CAMERA_LABEL_CHAR = 7;
export const CAMERA_LABEL_HEIGHT = 18;

/**
 * What of the camera frame a point is on, with the server's reach: the handle (8 px), then the
 * border (6 px) or the label chip above the top left corner. `perPixel` is slide units per
 * screen pixel.
 */
export function cameraFrameHit(
  frame: CameraFrameShape,
  point: { x: number; y: number },
  perPixel: number,
): "handle" | "border" | "label" | null {
  if (Math.hypot(frame.handle[0] - point.x, frame.handle[1] - point.y) <= 8 * perPixel) {
    return "handle";
  }
  const { corners } = frame;
  for (let i = 0; i < corners.length; i++) {
    const [ax, ay] = corners[i];
    const [bx, by] = corners[(i + 1) % corners.length];
    const dx = bx - ax;
    const dy = by - ay;
    const lengthSquared = dx * dx + dy * dy;
    const t =
      lengthSquared === 0
        ? 0
        : Math.min(1, Math.max(0, ((point.x - ax) * dx + (point.y - ay) * dy) / lengthSquared));
    if (Math.hypot(point.x - ax - t * dx, point.y - ay - t * dy) <= 6 * perPixel) return "border";
  }
  const [tx, ty] = corners[0];
  const width = (CAMERA_LABEL_CHAR * [...frame.label].length + 10) * perPixel;
  if (
    point.x >= tx &&
    point.x <= tx + width &&
    point.y <= ty &&
    point.y >= ty - CAMERA_LABEL_HEIGHT * perPixel
  ) {
    return "label";
  }
  return null;
}
