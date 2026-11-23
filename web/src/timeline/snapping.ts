/** Snapping for keyframe drags in the timeline (feature 013, research R-04). */

export const FRAMES_PER_SECOND = 30;

/** Milliseconds as seconds with two decimals, as the timeline shows times. */
export function formatSeconds(ms: number): string {
  return (ms / 1000).toFixed(2);
}
/** How close, in pixels, a key must come to the playhead or another key to snap to it. */
export const SNAP_PX = 6;

/** The whole-frame time nearest to `ms`, never below 0. */
export function roundToFrame(ms: number): number {
  if (!Number.isFinite(ms) || ms <= 0) return 0;
  return Math.round((Math.round((ms * FRAMES_PER_SECOND) / 1000) * 1000) / FRAMES_PER_SECOND);
}

export interface SnapInput {
  /** The pointer's offset since the drag began, in ms. */
  raw: number;
  /** The time of the key under the pointer when the drag began. */
  anchor: number;
  /** The times of every dragged key. */
  picked: number[];
  /** Times that attract dragged keys: the playhead and keys not being dragged. */
  targets: number[];
  /** Track pixels per millisecond at the current zoom. */
  pxPerMs: number;
  /** Shift held: snap to frames only. */
  frameOnly: boolean;
}

export interface Snapped {
  /** The offset to send, in ms. */
  offset: number;
  /** The time a guide is drawn at, when a key snapped to a target. */
  guide: number | null;
}

/** The snapped offset for a drag of keys: to a nearby target, else to whole frames, and never
 * so far left that a dragged key goes below 0. */
export function snapOffset(input: SnapInput): Snapped {
  const { raw, anchor, picked, targets, pxPerMs, frameOnly } = input;
  const earliest = picked.length ? Math.min(...picked) : anchor;
  const clamp = (offset: number) => Math.max(offset, -earliest);
  if (!frameOnly && pxPerMs > 0) {
    const reach = SNAP_PX / pxPerMs;
    let best: { distance: number; offset: number; target: number } | null = null;
    for (const time of picked) {
      for (const target of targets) {
        const distance = Math.abs(time + raw - target);
        if (distance <= reach && (best === null || distance < best.distance)) {
          best = { distance, offset: target - time, target };
        }
      }
    }
    if (best && best.offset >= -earliest) return { offset: best.offset, guide: best.target };
  }
  return { offset: clamp(roundToFrame(anchor + raw) - anchor), guide: null };
}

/** A key on a track, as far as replacing goes. */
export interface TrackKey {
  element: string;
  property: string;
  at: number;
}

/** The keys not being dragged that dragged keys now sit on, and so would replace on drop
 * (FR-003). Times are whole milliseconds on the server, so they are compared rounded. */
export function replacedKeys(moved: TrackKey[], kept: TrackKey[]): TrackKey[] {
  return kept.filter((k) =>
    moved.some((m) => m.element === k.element && m.property === k.property && Math.round(m.at) === Math.round(k.at)),
  );
}
