/** The time range the timeline's track area shows (feature 013, US5, research R-12). */

export interface TimelineView {
  fromMs: number;
  toMs: number;
  /** Showing the whole segment; it refits when the segment's length changes. */
  fitted: boolean;
}

/** What an empty segment shows, so keys can be added to it (FR-018). */
export const EMPTY_SEGMENT_MS = 2000;
/** A short segment still gets a ruler this long. */
const SHORTEST_MS = 1000;
/** The closest zoom: this much time across the track area. */
const NARROWEST_MS = 100;

/** The time across the track area when the whole segment is shown. */
export function fitLength(duration: number): number {
  return duration <= 0 ? EMPTY_SEGMENT_MS : Math.max(duration, SHORTEST_MS);
}

export function fit(duration: number): TimelineView {
  return { fromMs: 0, toMs: fitLength(duration), fitted: true };
}

function clampRange(fromMs: number, width: number, duration: number): TimelineView {
  const total = fitLength(duration);
  const w = Math.min(Math.max(width, NARROWEST_MS), total);
  const from = Math.min(Math.max(fromMs, 0), total - w);
  return { fromMs: from, toMs: from + w, fitted: w >= total };
}

/** Zooms by `factor` (above 1 zooms in) keeping the time under the pointer where it is. */
export function zoom(view: TimelineView, anchorMs: number, factor: number, duration: number): TimelineView {
  const width = view.toMs - view.fromMs;
  const next = width / factor;
  const from = anchorMs - ((anchorMs - view.fromMs) * next) / width;
  return clampRange(from, next, duration);
}

/** Moves the range by `deltaMs`, staying within the segment. */
export function pan(view: TimelineView, deltaMs: number, duration: number): TimelineView {
  return clampRange(view.fromMs + deltaMs, view.toMs - view.fromMs, duration);
}

/** During playback: pages to the playhead when it leaves the range (FR-017). */
export function follow(view: TimelineView, playheadMs: number, duration: number): TimelineView {
  if (view.fitted || (playheadMs >= view.fromMs && playheadMs <= view.toMs)) return view;
  return clampRange(playheadMs, view.toMs - view.fromMs, duration);
}

/** The ruler's label step: the finest of frames, half seconds and whole seconds (or more when
 * zoomed far out) that keeps labels at least 60 px apart. */
export function rulerStep(view: TimelineView, widthPx: number): number {
  const pxPerMs = widthPx / Math.max(1, view.toMs - view.fromMs);
  const frame = 1000 / 30;
  // Frames are labelled only once less than a second is shown.
  const steps = view.toMs - view.fromMs <= 1000 ? [frame, frame * 5, 500, 1000] : [500, 1000, 2000, 5000, 10000];
  for (const step of steps) {
    if (step * pxPerMs >= 60) return step;
  }
  return 30000;
}
