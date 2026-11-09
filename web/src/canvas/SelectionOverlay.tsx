import { useEditor } from "../connection/store";

/** Selection outlines, drawn only from the geometry of the frame on screen. */
export function SelectionOverlay() {
  const geometry = useEditor((s) => s.geometry);
  const [width, height] = useEditor((s) => s.resolution);
  return (
    <svg
      className="pointer-events-none absolute inset-0 h-full w-full"
      viewBox={`0 0 ${width} ${height}`}
      data-testid="selection-overlay"
    >
      {geometry?.bounds.map((b) => {
        const box = { x: b.x, y: b.y, width: b.w, height: b.h, fill: "none" };
        return (
          // The dark edge keeps the outline visible on any slide content.
          <g key={b.id}>
            <rect
              {...box}
              stroke="var(--color-bg)"
              strokeWidth={3.5}
              vectorEffect="non-scaling-stroke"
            />
            <rect
              {...box}
              data-element={b.id}
              stroke="var(--color-accent-200)"
              strokeWidth={1.5}
              vectorEffect="non-scaling-stroke"
            />
          </g>
        );
      })}
    </svg>
  );
}
