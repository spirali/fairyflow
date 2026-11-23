import { Tooltip } from "radix-ui";
import type { PointerEvent as ReactPointerEvent } from "react";
import type { KeyInfo } from "../connection/generated/KeyInfo";
import { FRAMES_PER_SECOND, formatSeconds } from "./snapping";

/** The outline of each easing's marker in a 10×10 box (design addendum "Easing shapes"). */
export const EASE_SHAPES: Record<string, string> = {
  // Smooth at both ends.
  "ease-in-out": "M5 0.5 A4.5 4.5 0 1 1 4.99 0.5 Z",
  // Constant speed: sharp corners.
  linear: "M5 0 L10 5 L5 10 L0 5 Z",
  // Starts slowly, arrives fast: pointed on the left, round on the right.
  "ease-in": "M0.5 5 L5 0.5 A4.5 4.5 0 0 1 5 9.5 Z",
  // Arrives slowly: round on the left, where it lands, pointed on the right.
  "ease-out": "M9.5 5 L5 9.5 A4.5 4.5 0 0 1 5 0.5 Z",
  // Holds, then jumps.
  step: "M1 1 H9 V9 H1 Z",
};

function frame(ms: number): string {
  return String(Math.round((ms * FRAMES_PER_SECOND) / 1000)).padStart(3, "0");
}

/** One keyframe ◆ on a track: selectable, draggable, with a tooltip (design addendum). */
export function KeyMarker({
  element,
  property,
  info,
  left,
  selected,
  elementSelected,
  alive,
  first,
  onPointerDown,
  onContextMenu,
}: {
  element: string;
  property: string;
  info: KeyInfo;
  /** Position along the track, as a percentage. */
  left: number;
  selected: boolean;
  elementSelected: boolean;
  alive: boolean;
  /** The first key of its track in this segment, whose easing has no effect. */
  first: boolean;
  onPointerDown: (event: ReactPointerEvent<HTMLButtonElement>) => void;
  onContextMenu?: (event: React.MouseEvent<HTMLButtonElement>) => void;
}) {
  const fill = selected ? "text-accent-200" : elementSelected ? "text-accent" : "text-neutral-500";
  const shape = EASE_SHAPES[info.ease] ?? EASE_SHAPES.linear;
  return (
    <Tooltip.Root delayDuration={400}>
      <Tooltip.Trigger asChild>
        <button
          type="button"
          data-key={info.at}
          data-key-element={element}
          data-key-property={property}
          data-selected={selected || undefined}
          data-ease={info.ease}
          aria-label={`Keyframe at ${formatSeconds(info.at)} s`}
          aria-pressed={selected}
          onPointerDown={onPointerDown}
          onContextMenu={onContextMenu}
          className={`group absolute top-1/2 grid h-[13px] w-[13px] cursor-ew-resize place-items-center ${alive ? "" : "opacity-40"}`}
          style={{ left: `${left}%`, transform: "translate(-50%, -50%)" }}
        >
          <svg
            viewBox="0 0 10 10"
            aria-hidden
            className={`block h-[9px] w-[9px] overflow-visible transition-[width,height] group-hover:h-[11px] group-hover:w-[11px] ${fill} ${
              first && !selected ? "opacity-60" : ""
            }`}
          >
            <path
              d={shape}
              fill="currentColor"
              stroke={selected ? "var(--color-accent-500)" : "none"}
              strokeWidth={selected ? 3 : 0}
              paintOrder="stroke"
            />
          </svg>
        </button>
      </Tooltip.Trigger>
      <Tooltip.Portal>
        <Tooltip.Content
          side="top"
          sideOffset={6}
          data-testid="key-tooltip"
          className="z-50 rounded-[5px] border border-divider bg-surface px-2 py-1 font-mono text-[11px] leading-[1.4] shadow-md"
        >
          <div>
            <span className="text-neutral-200">{property}</span>
            <span className="text-neutral-500"> · </span>
            <span className="text-neutral-200">{formatSeconds(info.at)} s</span>
            <span className="text-neutral-500"> · f {frame(info.at)}</span>
          </div>
          <div>
            <span className="text-neutral-200">{info.value}</span>
            <span className="text-neutral-500"> · </span>
            <span className="text-neutral-200">{info.ease}</span>
            {first && <span className="text-neutral-500"> · first in segment</span>}
          </div>
        </Tooltip.Content>
      </Tooltip.Portal>
    </Tooltip.Root>
  );
}
