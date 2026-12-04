import { ContextMenu } from "radix-ui";
import { send } from "../connection/client";
import type { SegmentRow } from "../connection/generated/SegmentRow";
import { LABEL_WIDTH, TRACK_END_MARGIN } from "./Tracks";
import type { TimelineView } from "./timelineView";

/**
 * The idle tail, unlike the dark grey time after the end (hatched at 135°): a warm tint, wider
 * stripes the other way, and a solid line where it starts.
 */
const IDLE = {
  backgroundColor: "color-mix(in srgb, var(--color-warning) 12%, transparent)",
  backgroundImage:
    "repeating-linear-gradient(45deg, transparent 0 6px, color-mix(in srgb, var(--color-warning) 28%, transparent) 6px 10px)",
  borderLeft: "2px solid var(--color-warning)",
};

export const REMOVE_IDLE = "Remove idle time";

/** Why the segment's end is marked idle, for tooltips. */
export function idleExplanation(segment: SegmentRow): string {
  const idle = segment.duration_ms - (segment.idle_from_ms ?? segment.duration_ms);
  return (
    `Nothing changes for the last ${Number((idle / 1000).toFixed(2))} s of this segment: when presenting, ` +
    `Next plays it with no visible effect. Right-click for “${REMOVE_IDLE}”.`
  );
}

export function RemoveIdleItem({ index }: { index: number }) {
  return (
    <ContextMenu.Item
      onSelect={() => send({ type: "remove_idle_time", index })}
      className="cursor-default rounded-sm px-2 py-1 text-neutral-200 outline-none data-[highlighted]:bg-neutral-800"
    >
      {REMOVE_IDLE}
    </ContextMenu.Item>
  );
}

/**
 * The time from a segment's latest key to its end, where nothing changes: hatched over the rows,
 * with an "idle" tag whose context menu removes it.
 */
export function IdleTail({
  segment,
  index,
  view,
}: {
  segment: SegmentRow;
  index: number;
  view: TimelineView;
}) {
  const from = segment.idle_from_ms;
  const to = segment.duration_ms;
  if (from === null || to <= view.fromMs || from >= view.toMs) return null;
  const length = view.toMs - view.fromMs;
  const left = Math.max(0, (from - view.fromMs) / length);
  const right = Math.min(1, (to - view.fromMs) / length);
  const title = idleExplanation(segment);
  return (
    <div
      className="pointer-events-none absolute top-0 bottom-0"
      style={{ left: LABEL_WIDTH, right: TRACK_END_MARGIN }}
    >
      <div
        data-testid="idle-tail"
        data-from={from}
        className="absolute top-0 bottom-0"
        style={{ ...IDLE, left: `${left * 100}%`, width: `${(right - left) * 100}%` }}
      />
      <ContextMenu.Root>
        <ContextMenu.Trigger asChild>
          <span
            data-testid="idle-tag"
            title={title}
            onPointerDown={(event) => event.stopPropagation()}
            className="pointer-events-auto absolute top-[2px] ml-[4px] cursor-default rounded-[3px] border border-warning px-[4px] font-mono text-[10px] leading-[12px] text-warning"
            style={{ left: `${left * 100}%` }}
          >
            idle
          </span>
        </ContextMenu.Trigger>
        <ContextMenu.Portal>
          <ContextMenu.Content
            className="z-40 rounded-lg bg-surface p-1 text-[12.5px]"
            style={{ boxShadow: "var(--shadow-lg)" }}
          >
            <RemoveIdleItem index={index} />
          </ContextMenu.Content>
        </ContextMenu.Portal>
      </ContextMenu.Root>
    </div>
  );
}
