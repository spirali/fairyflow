import { type PointerEvent, useRef, memo } from "react";
import type { BirthBadge } from "../connection/generated/BirthBadge";
import type { Overlay } from "../connection/generated/Overlay";
import { useEditor } from "../connection/store";
import { updateGrid } from "./popoverState";

/** Arrange in grid's cell outlines and draggable ✛ origin (design addendum "Grid preview"). */
export function GridPreview({ overlay, px }: { overlay: Overlay; px: number }) {
  const drag = useRef<{ x: number; y: number; origin: [number, number] } | null>(null);
  const grid = overlay.grid;
  if (!grid) return null;
  const [ox, oy] = grid.origin;
  const r = 7 * px;
  const onDown = (event: PointerEvent<SVGGElement>) => {
    event.stopPropagation();
    event.preventDefault();
    event.currentTarget.setPointerCapture(event.pointerId);
    drag.current = { x: event.clientX, y: event.clientY, origin: [ox, oy] };
  };
  const onMove = (event: PointerEvent<SVGGElement>) => {
    const start = drag.current;
    if (!start) return;
    updateGrid({
      origin: [
        Math.round(start.origin[0] + (event.clientX - start.x) * px),
        Math.round(start.origin[1] + (event.clientY - start.y) * px),
      ],
    });
  };
  const onUp = (event: PointerEvent<SVGGElement>) => {
    event.stopPropagation();
    drag.current = null;
  };
  return (
    <g data-testid="grid-preview">
      {grid.cells.map((cell) => (
        <rect
          key={cell.id}
          data-grid-cell={cell.id}
          x={cell.x}
          y={cell.y}
          width={cell.w}
          height={cell.h}
          fill="none"
          stroke="var(--color-accent-600)"
          strokeWidth={1}
          strokeDasharray="4 3"
          vectorEffect="non-scaling-stroke"
        />
      ))}
      <g
        data-testid="grid-origin"
        style={{ pointerEvents: "all", cursor: "move" }}
        onPointerDown={onDown}
        onPointerMove={onMove}
        onPointerUp={onUp}
      >
        <rect x={ox - r} y={oy - r} width={2 * r} height={2 * r} fill="transparent" />
        <line x1={ox - r} y1={oy} x2={ox + r} y2={oy} stroke="var(--color-accent-300)" strokeWidth={2} vectorEffect="non-scaling-stroke" />
        <line x1={ox} y1={oy - r} x2={ox} y2={oy + r} stroke="var(--color-accent-300)" strokeWidth={2} vectorEffect="non-scaling-stroke" />
        <circle cx={ox} cy={oy} r={2 * px} fill="var(--color-accent-300)" />
      </g>
    </g>
  );
}

// Selectors must return the same object when nothing changed, or the store loops.
const NO_BIRTHS: BirthBadge[] = [];

/**
 * Stagger births' "seg N" badges at each element's top right (wireframe 7b), placed where the
 * server says: elements not alive at the playhead have no outline in the frame.
 */
function BirthBadgesView({ width, height }: { width: number; height: number }) {
  const births = useEditor((s) =>
    s.popover?.kind === "stagger" ? (s.dryRun?.births ?? NO_BIRTHS) : NO_BIRTHS,
  );
  return (
    <>
      {births.map((birth) => (
        <div
          key={birth.id}
          data-birth-badge={birth.id}
          className="pointer-events-none absolute -translate-x-full -translate-y-1/2 rounded-[4px] bg-accent-900 px-[5px] font-mono text-[10.5px] text-accent-200"
          style={{ left: `${(birth.x / width) * 100}%`, top: `${(birth.y / height) * 100}%` }}
        >
          seg {birth.segment}
        </div>
      ))}
    </>
  );
}

/** Drawn again only when its props change: the overlay is resent with every frame. */
export const BirthBadges = memo(BirthBadgesView);
