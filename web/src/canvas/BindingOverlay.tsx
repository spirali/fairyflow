import { memo } from "react";
import type { Overlay } from "../connection/generated/Overlay";

/**
 * The selection's expressions as links (feature 017): a dashed outline on what is read, a dot at
 * its middle and a dashed line to the element that reads it, one per pair however many properties
 * read it. What reads the selection is drawn fainter.
 */
function BindingShapesView({ overlay, px }: { overlay: Overlay; px: number }) {
  const targets = new Map<string, NonNullable<(typeof overlay.relations)[number]["target"]>>();
  for (const line of overlay.relations) {
    if (line.target && !line.follower) targets.set(line.target.id, line.target);
  }
  return (
    <g data-testid="binding-overlay">
      {[...targets.values()].map((t) => (
        <rect
          key={`target-${t.id}`}
          data-binding-target={t.id}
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
      {overlay.relations.map((line, index) => (
        <g
          // The position keeps keys apart when an element reads the same one from two places.
          key={`${line.id}-${line.target?.id}-${index}`}
          data-testid={`binding-line-${line.id}`}
          data-follower={line.follower ? "" : undefined}
          opacity={line.follower ? 0.55 : 1}
        >
          <line
            x1={line.from[0]}
            y1={line.from[1]}
            x2={line.to[0]}
            y2={line.to[1]}
            stroke="var(--color-accent-400)"
            strokeWidth={1}
            strokeDasharray="4 3"
            vectorEffect="non-scaling-stroke"
          />
          <circle cx={line.from[0]} cy={line.from[1]} r={3 * px} fill="var(--color-accent)" />
        </g>
      ))}
    </g>
  );
}

/** Drawn again only when its props change: the overlay is resent with every frame. */
export const BindingShapes = memo(BindingShapesView);
