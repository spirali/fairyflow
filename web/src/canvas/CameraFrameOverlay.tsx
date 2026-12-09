import type { CameraFrameView } from "../connection/generated/CameraFrameView";

/**
 * The camera frame of the flat view (feature 036): what the selected zoom group or the slide
 * shows through its camera, on the unzoomed content. The surroundings are darkened to 45%, and
 * the frame has a 2 px accent border and a 10 px handle at its bottom right. The server decides
 * what a press grabs, so none of this takes pointer events.
 */
export function CameraFrameShapes({
  frame,
  width,
  height,
  px,
}: {
  frame: CameraFrameView;
  width: number;
  height: number;
  px: number;
}) {
  const polygon = frame.corners.map(([x, y]) => `${x},${y}`).join(" ");
  const [hx, hy] = frame.handle;
  return (
    <g data-testid="camera-frame">
      <path
        d={`M0 0H${width}V${height}H0Z M${frame.corners.map(([x, y]) => `${x} ${y}`).join("L")}Z`}
        fill="black"
        fillOpacity={0.55}
        fillRule="evenodd"
      />
      <polygon
        points={polygon}
        fill="none"
        stroke="var(--color-accent)"
        strokeWidth={2}
        vectorEffect="non-scaling-stroke"
      />
      <rect
        data-testid="camera-handle"
        x={hx - 5 * px}
        y={hy - 5 * px}
        width={10 * px}
        height={10 * px}
        fill="var(--color-accent-200)"
        stroke="var(--color-bg)"
        strokeWidth={1.5}
        vectorEffect="non-scaling-stroke"
      />
    </g>
  );
}

/** The label chip at the top left of the frame, outside it. */
export function CameraFrameLabel({
  frame,
  width,
  height,
}: {
  frame: CameraFrameView;
  width: number;
  height: number;
}) {
  const [x, y] = frame.corners[0];
  return (
    <div
      data-testid="camera-label"
      className="pointer-events-none absolute -translate-y-full whitespace-nowrap rounded-[4px] bg-accent-900 px-[6px] py-px font-mono text-[10.5px] text-accent-200"
      style={{ left: `${(x / width) * 100}%`, top: `${(y / height) * 100}%` }}
    >
      {frame.label}
    </div>
  );
}
