import { memo } from "react";
import type { Overlay } from "../connection/generated/Overlay";

/**
 * The selection's expressions as links (feature 017): a dashed outline on what is read, a dot at
 * its middle and a dashed line to the element that reads it. What reads the selection is drawn
 * fainter.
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
          // A property can read the same element twice, so the position keeps keys apart.
          key={`${line.id}-${line.label}-${index}`}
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

/** The expression beside each line: `y: title.y + 50`. */
function BindingLabelsView({
  overlay,
  width,
  height,
}: {
  overlay: Overlay;
  width: number;
  height: number;
}) {
  return (
    <>
      {overlay.relations
        .filter((line) => !line.follower)
        .map((line, index) => {
          const x = (line.from[0] + line.to[0]) / 2;
          const y = (line.from[1] + line.to[1]) / 2;
          return (
            <div
              key={`${line.id}-${line.label}-${index}`}
              data-binding-label-of={line.id}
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

/** Drawn again only when its props change: the overlay is resent with every frame. */
export const BindingShapes = memo(BindingShapesView);

/** Drawn again only when its props change: the overlay is resent with every frame. */
export const BindingLabels = memo(BindingLabelsView);
