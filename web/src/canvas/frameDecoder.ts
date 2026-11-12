/** Frames rendered by the server: a 24-byte header, then RGBA pixels for one rectangle. */

const HEADER_BYTES = 24;

export interface FramePart {
  seq: number;
  x: number;
  y: number;
  width: number;
  height: number;
  /** How many more parts of the same frame follow; the last is acknowledged. */
  remaining: number;
  pixels: Uint8ClampedArray<ArrayBuffer>;
}

export function parseFrame(buffer: ArrayBuffer): FramePart {
  const view = new DataView(buffer);
  return {
    seq: view.getUint32(0, true),
    x: view.getUint32(4, true),
    y: view.getUint32(8, true),
    width: view.getUint32(12, true),
    height: view.getUint32(16, true),
    remaining: view.getUint32(20, true),
    pixels: new Uint8ClampedArray(buffer, HEADER_BYTES),
  };
}

/** Draws one part of a frame onto a canvas already sized to the frame. */
export function drawFramePart(canvas: HTMLCanvasElement, part: Pick<FramePart, "x" | "y" | "width" | "height" | "pixels">): void {
  const image = new ImageData(part.pixels, part.width, part.height);
  canvas.getContext("2d", { alpha: false })!.putImageData(image, part.x, part.y);
}
