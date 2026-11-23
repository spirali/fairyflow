import { useCallback, useEffect, useRef, useState } from "react";
import { send } from "../connection/client";
import type { KeyPickRow } from "../connection/generated/KeyPickRow";
import { useEditor } from "../connection/store";
import { type TrackKey, formatSeconds, replacedKeys, roundToFrame, snapOffset } from "./snapping";

/** Pixels the pointer must move before a press becomes a drag. */
const DRAG_THRESHOLD = 3;

export interface DragView {
  /** What the chip shows: `+0.20 s` for a move, `×1.50` for a stretch. */
  chip: string;
  /** Where a snap guide is drawn, in ms. */
  guide: number | null;
  /** The dragged keys at the times they are shown at now. */
  moved: KeyPickRow[];
  /** Keys not being dragged that a dragged key sits on, which the drop would replace. */
  replaced: TrackKey[];
}

interface Drag {
  mode: "shift" | "stretch";
  startX: number;
  /** The time under the pointer when the drag began: a key, or a stretch edge. */
  anchor: number;
  /** For a stretch: the opposite edge, which stays. */
  about: number;
  picks: KeyPickRow[];
  targets: number[];
  /** The keys not being dragged, as they were when the drag began. */
  kept: TrackKey[];
  started: boolean;
  pointerId: number;
}

function seconds(ms: number): string {
  return `${ms >= 0 ? "+" : "−"}${formatSeconds(Math.abs(ms))} s`;
}

/** Drags of picked keys: a move (shift) or an Alt-drag of a selection's edge (stretch),
 * streamed to the server as a key gesture (research R-03, R-04, R-11). `pxPerMs` gives the
 * current scale of the track area. */
export function useKeyDrag(pxPerMs: () => number) {
  const [view, setView] = useState<DragView | null>(null);
  const drag = useRef<Drag | null>(null);

  const cancel = useCallback(() => {
    if (drag.current?.started) send({ type: "key_gesture_cancel" });
    drag.current = null;
    setView(null);
  }, []);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (useEditor.getState().connection !== "open") return;
      if (event.key === "Escape" && drag.current) {
        event.preventDefault();
        event.stopPropagation();
        cancel();
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [cancel]);

  const watch = useCallback(
    (event: React.PointerEvent, capture: Element, mode: Drag["mode"], anchor: number, about: number, picks: KeyPickRow[]) => {
      const { tracks, geometry } = useEditor.getState();
      const isPicked = (element: string, property: string, at: number) =>
        picks.some((p) => p.element === element && p.property === property && p.at === at);
      // Taken now: while the drag runs, the server's preview leaves out the keys it replaces.
      const kept = tracks.flatMap((row) =>
        row.keys
          .filter((k) => !isPicked(row.element, row.property, k.at))
          .map((k) => ({ element: row.element, property: row.property, at: k.at })),
      );
      const targets = kept.map((k) => k.at);
      if (geometry) targets.push(geometry.ms);
      // The pressed marker may be re-rendered as the keys move, so the drag is captured by a
      // container that stays.
      capture.setPointerCapture(event.pointerId);
      drag.current = { mode, startX: event.clientX, anchor, about, picks, targets, kept, started: false, pointerId: event.pointerId };
    },
    [],
  );

  /** Starts watching a press on a key that is (now) selected. */
  const begin = useCallback(
    (event: React.PointerEvent, anchor: number, picks: KeyPickRow[], capture: Element) =>
      watch(event, capture, "shift", anchor, 0, picks),
    [watch],
  );

  /** Starts watching an Alt-press on a stretch handle at `edge`, scaling about `about`. */
  const beginStretch = useCallback(
    (event: React.PointerEvent, edge: number, about: number, picks: KeyPickRow[], capture: Element) =>
      watch(event, capture, "stretch", edge, about, picks),
    [watch],
  );

  const move = useCallback(
    (event: React.PointerEvent) => {
      const current = drag.current;
      if (!current || event.pointerId !== current.pointerId) return;
      const dx = event.clientX - current.startX;
      if (!current.started) {
        if (Math.abs(dx) < DRAG_THRESHOLD) return;
        current.started = true;
        send({
          type: "key_gesture_begin",
          kind: current.mode,
          picks: current.picks,
          about_ms: current.mode === "stretch" ? current.about : null,
        });
      }
      const scale = pxPerMs();
      const raw = scale > 0 ? dx / scale : 0;
      if (current.mode === "shift") {
        const snapped = snapOffset({
          raw,
          anchor: current.anchor,
          picked: current.picks.map((p) => p.at),
          targets: current.targets,
          pxPerMs: scale,
          frameOnly: event.shiftKey,
        });
        send({ type: "key_gesture_update", by_ms: snapped.offset, factor: null });
        const moved = current.picks.map((p) => ({ ...p, at: p.at + snapped.offset }));
        setView({ chip: seconds(snapped.offset), guide: snapped.guide, moved, replaced: replacedKeys(moved, current.kept) });
        return;
      }
      // A stretch: the dragged edge lands on a frame, and stays on its own side of the other.
      const span = current.anchor - current.about;
      let edge = roundToFrame(current.anchor + raw);
      const frame = 1000 / 30;
      if (span > 0) edge = Math.max(edge, current.about + frame);
      else edge = Math.min(edge, current.about - frame);
      const factor = (edge - current.about) / span;
      send({ type: "key_gesture_update", by_ms: null, factor });
      const moved = current.picks.map((p) => ({ ...p, at: roundToFrame(current.about + (p.at - current.about) * factor) }));
      setView({ chip: `×${factor.toFixed(2)}`, guide: null, moved, replaced: replacedKeys(moved, current.kept) });
    },
    [pxPerMs],
  );

  /** Ends a press. Returns whether it was a drag (so a click should not act). */
  const end = useCallback((event: React.PointerEvent): boolean => {
    const current = drag.current;
    if (!current || event.pointerId !== current.pointerId) return false;
    drag.current = null;
    setView(null);
    if (current.started) send({ type: "key_gesture_end" });
    return current.started;
  }, []);

  return { view, begin, beginStretch, move, end, cancel };
}
