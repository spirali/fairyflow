import type { Overlay } from "../connection/generated/Overlay";
import type { OverlayRelation } from "../connection/generated/OverlayRelation";

/** Whether the arrow overlay already draws this relation's target and label. */
const drawnByArrow = (overlay: Overlay, line: OverlayRelation) => overlay.arrow !== null && line.end !== null && !line.follower;

/**
 * The selection's relations as links: a dashed outline on what is referred to, a dot on the
 * point referred to and a dashed line to the element's own anchor, which is the offset. What
 * directly follows the selection is drawn fainter. While a drag stretches them, the lines turn
 * accent and their dashes flow toward the point referred to.
 */
export function RelationShapes({ overlay, px }: { overlay: Overlay; px: number }) {
  const moving = overlay.moving;
  const targets = new Map<string, NonNullable<OverlayRelation["target"]>>();
  for (const line of overlay.relations) {
    if (line.target && !line.follower && !drawnByArrow(overlay, line)) targets.set(line.target.id, line.target);
  }
  return (
    <g data-testid="relation-overlay" data-moving={moving ? "" : undefined}>
      {[...targets.values()].map((t) => (
        <rect
          key={`target-${t.id}`}
          data-relation-target={t.id}
          x={t.x}
          y={t.y}
          width={t.w}
          height={t.h}
          fill="none"
          stroke="var(--color-accent-500)"
          strokeWidth={1}
          strokeDasharray="4 3"
          vectorEffect="non-scaling-stroke"
        />
      ))}
      {overlay.relations.map((line) => {
        const key = `${line.id}-${line.end ?? "position"}`;
        const live = moving && !line.follower;
        return (
          <g
            key={key}
            data-relation={line.id}
            data-relation-end={line.end ?? "position"}
            data-follower={line.follower ? "" : undefined}
            opacity={line.follower ? 0.55 : 1}
          >
            {/* Drawn from the point referred to, so the flowing dashes move toward it. */}
            <line
              x1={line.from[0]}
              y1={line.from[1]}
              x2={line.to[0]}
              y2={line.to[1]}
              stroke={live ? "var(--color-accent)" : "var(--color-accent-400)"}
              strokeWidth={live ? 1.5 : 1}
              strokeDasharray="4 3"
              className={live ? "relation-ants" : undefined}
              vectorEffect="non-scaling-stroke"
            />
            <circle cx={line.from[0]} cy={line.from[1]} r={3 * px} fill="var(--color-accent)" />
            {line.follower && (
              <circle
                cx={line.to[0]}
                cy={line.to[1]}
                r={3 * px}
                fill="none"
                stroke="var(--color-accent-400)"
                strokeWidth={1}
                vectorEffect="non-scaling-stroke"
              />
            )}
          </g>
        );
      })}
    </g>
  );
}

/** The expression beside each selected relation's line, as the panel shows it: `ƒ box.right + (40, 0)`. */
export function RelationLabels({ overlay, width, height }: { overlay: Overlay; width: number; height: number }) {
  return (
    <>
      {overlay.relations
        .filter((line) => !line.follower && !drawnByArrow(overlay, line))
        .map((line) => {
          const x = (line.from[0] + line.to[0]) / 2;
          const y = (line.from[1] + line.to[1]) / 2;
          return (
            <div
              key={`${line.id}-${line.end ?? "position"}`}
              data-relation-label-of={line.id}
              className="pointer-events-none absolute whitespace-nowrap rounded-[5px] border border-accent-700 bg-surface px-[6px] py-px font-mono text-[10.5px] text-accent-200"
              style={{
                left: `calc(${(x / width) * 100}% + 8px)`,
                top: `calc(${(y / height) * 100}% - 22px)`,
              }}
            >
              ƒ {line.label}
            </div>
          );
        })}
    </>
  );
}
