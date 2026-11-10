import { useEditor } from "../connection/store";

/** Selection outlines, drawn only from the geometry of the frame on screen. */
export function SelectionOverlay() {
  const geometry = useEditor((s) => s.geometry);
  const previewBounds = useEditor((s) => s.previewBounds);
  const [width, height] = useEditor((s) => s.resolution);
  const messageBounds = useEditor(
    (s) => s.programQuestion?.bounds ?? s.elementMessage?.bounds ?? null,
  );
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
      {messageBounds && (
        <rect
          data-message-anchor
          x={messageBounds.x}
          y={messageBounds.y}
          width={messageBounds.w}
          height={messageBounds.h}
          fill="none"
        />
      )}
      {previewBounds.map((b) => (
        <rect
          key={b.id}
          data-preview={b.id}
          x={b.x}
          y={b.y}
          width={b.w}
          height={b.h}
          fill="none"
          stroke="var(--color-accent-400)"
          strokeWidth={2}
          vectorEffect="non-scaling-stroke"
          style={{
            filter:
              "drop-shadow(0 0 6px color-mix(in srgb, var(--color-accent-400) 35%, transparent))",
          }}
        />
      ))}
    </svg>
  );
}
