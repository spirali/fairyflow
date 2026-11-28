import { ContextMenu, Tooltip } from "radix-ui";
import { memo, useCallback, useMemo, useRef, useState } from "react";
import { send } from "../connection/client";
import type { KeyPickRow } from "../connection/generated/KeyPickRow";
import type { TrackRow } from "../connection/generated/TrackRow";
import { useEditor } from "../connection/store";
import { KeyMarker } from "./KeyMarker";
import { type HeaderRow, buildRows, coveredPicks } from "./rows";
import { TrackHeader } from "./TrackHeader";
import { LABEL_WIDTH, ROW_HEIGHT, TRACK_END_MARGIN } from "./trackLayout";
import { roundToFrame } from "./snapping";
import { useKeyDrag } from "./useKeyDrag";

const EASES = ["linear", "ease-in", "ease-out", "ease-in-out", "step"] as const;

type MenuTarget =
  | { kind: "key" }
  | { kind: "track"; element: string; property: string; ms: number }
  | { kind: "none" };

const itemClass =
  "flex cursor-default items-center justify-between gap-6 rounded-sm px-2 h-[28px] text-neutral-200 outline-none data-[highlighted]:bg-neutral-800 data-[disabled]:text-neutral-500";

export { LABEL_WIDTH, ROW_HEIGHT, TRACK_END_MARGIN };

/** One key as text, for looking it up in a set. */
const pickKey = (p: KeyPickRow) => `${p.element}\u0000${p.property}\u0000${p.segment}\u0000${p.at}`;

const samePick = (a: KeyPickRow, b: KeyPickRow) =>
  a.element === b.element && a.property === b.property && a.segment === b.segment && a.at === b.at;

interface Band {
  x0: number;
  y0: number;
  x1: number;
  y1: number;
}

/** The track rows of the current segment: keys can be selected, dragged and deleted
 * (feature 013, US1). `length` is the time shown across the track area, in ms. */
/** Memoized: the panel re-renders on every playback frame, and the rows only change with the
 * tracks, the selection and the view. */
export const Tracks = memo(TracksView);

function TracksView({ fromMs, toMs }: { fromMs: number; toMs: number }) {
  const length = toMs - fromMs;
  const pct = (ms: number) => ((ms - fromMs) / length) * 100;
  const shown = (ms: number) => ms >= fromMs - 1 && ms <= toMs + 1;
  const rows = useEditor((s) => s.tracks);
  const tree = useEditor((s) => s.tree);
  const treeCollapsed = useEditor((s) => s.treeCollapsed);
  const tracksFolded = useEditor((s) => s.tracksFolded);
  const selection = useEditor((s) => s.selection);
  const keySelection = useEditor((s) => s.keySelection);
  const segment = useEditor((s) => s.segments[s.currentSegment]);
  const container = useRef<HTMLDivElement>(null);
  const [band, setBand] = useState<Band | null>(null);
  const [menu, setMenu] = useState<MenuTarget>({ kind: "none" });
  const bandStart = useRef<{ x: number; y: number; extend: boolean } | null>(null);

  const trackWidth = useCallback(() => {
    const box = container.current?.getBoundingClientRect();
    return box ? box.width - LABEL_WIDTH - TRACK_END_MARGIN : 0;
  }, []);
  const pxPerMs = useCallback(() => {
    const width = trackWidth();
    return length > 0 ? width / length : 0;
  }, [length, trackWidth]);
  const drag = useKeyDrag(pxPerMs);
  // A key drag draws again on every pointer move; the rows only change with the tracks.
  const timelineRows = useMemo(
    () => buildRows(rows, tree, treeCollapsed, tracksFolded),
    [rows, tree, treeCollapsed, tracksFolded],
  );
  // While a drag runs, the server sends the keys at their previewed times.
  const picked = drag.view?.moved ?? keySelection;
  const selectedKeys = useMemo(() => new Set(picked.map(pickKey)), [picked]);
  const selectedElements = useMemo(() => new Set(selection), [selection]);

  if (rows.length === 0 || !segment) {
    // In the track area, clear of the segment's end line.
    return (
      <p className="relative py-2 text-[12px] text-neutral-500" style={{ paddingLeft: LABEL_WIDTH + 10 }}>
        No keyframes in this segment
      </p>
    );
  }

  const isSelected = (row: TrackRow, at: number) =>
    selectedKeys.has(pickKey({ element: row.element, property: row.property, segment: segment.id, at }));

  // A band drags every key under it (FR-014).
  const pressBand = (event: React.PointerEvent, row: HeaderRow) => {
    if (event.button !== 0 || !container.current) return;
    event.stopPropagation();
    const picks = coveredPicks(row, segment.id);
    if (picks.length === 0) return;
    useEditor.setState({ keySelection: picks });
    drag.begin(event, Math.min(...picks.map((p) => p.at)), picks, container.current);
  };

  // Stretch handles: at both ends of a selection that spans some time, on its topmost row (FR-015).
  const selectedTimes = keySelection.map((p) => p.at);
  const span = selectedTimes.length >= 2 ? [Math.min(...selectedTimes), Math.max(...selectedTimes)] : null;
  const handleRow = span
    ? timelineRows.findIndex(
        (r) => r.kind === "track" && keySelection.some((p) => p.element === r.row.element && p.property === r.row.property),
      )
    : -1;
  const pressStretch = (event: React.PointerEvent, edge: number, about: number) => {
    if (event.button !== 0 || !container.current) return;
    event.stopPropagation();
    if (!event.altKey) return;
    drag.beginStretch(event, edge, about, keySelection, container.current);
  };

  const pressKey = (event: React.PointerEvent, row: TrackRow, at: number) => {
    if (event.button !== 0) return;
    event.stopPropagation();
    const pick: KeyPickRow = { element: row.element, property: row.property, segment: segment.id, at };
    const already = keySelection.some((p) => samePick(p, pick));
    let picks: KeyPickRow[];
    if (event.shiftKey) {
      picks = already ? keySelection.filter((p) => !samePick(p, pick)) : [...keySelection, pick];
    } else {
      picks = already ? keySelection : [pick];
    }
    useEditor.setState({ keySelection: picks });
    if (!event.shiftKey) send({ type: "seek", segment: segment.id, ms: at });
    if (picks.some((p) => samePick(p, pick)) && container.current) drag.begin(event, at, picks, container.current);
  };

  const local = (event: React.PointerEvent) => {
    const box = container.current!.getBoundingClientRect();
    return { x: event.clientX - box.left, y: event.clientY - box.top };
  };

  const startBand = (event: React.PointerEvent<HTMLDivElement>) => {
    if (event.button !== 0) return;
    const point = local(event);
    if (point.x < LABEL_WIDTH) return;
    event.currentTarget.setPointerCapture(event.pointerId);
    bandStart.current = { ...point, extend: event.shiftKey };
    setBand({ x0: point.x, y0: point.y, x1: point.x, y1: point.y });
  };

  const moveBand = (event: React.PointerEvent<HTMLDivElement>) => {
    const start = bandStart.current;
    if (!start) return;
    const point = local(event);
    setBand({ x0: start.x, y0: start.y, x1: point.x, y1: point.y });
  };

  const finishBand = (event: React.PointerEvent<HTMLDivElement>) => {
    const start = bandStart.current;
    bandStart.current = null;
    setBand(null);
    if (!start || !container.current) return;
    const point = local(event);
    const box = container.current.getBoundingClientRect();
    const [left, right] = [Math.min(start.x, point.x), Math.max(start.x, point.x)];
    const [top, bottom] = [Math.min(start.y, point.y), Math.max(start.y, point.y)];
    const inside: KeyPickRow[] = [];
    if (right - left > 2 || bottom - top > 2) {
      for (const marker of container.current.querySelectorAll<HTMLElement>("[data-key]")) {
        const r = marker.getBoundingClientRect();
        const cx = r.left + r.width / 2 - box.left;
        const cy = r.top + r.height / 2 - box.top;
        if (cx >= left && cx <= right && cy >= top && cy <= bottom) {
          inside.push({
            element: marker.dataset.keyElement!,
            property: marker.dataset.keyProperty!,
            segment: segment.id,
            at: Number(marker.dataset.key),
          });
        }
      }
    }
    const kept = start.extend ? keySelection.filter((p) => !inside.some((q) => samePick(p, q))) : [];
    useEditor.setState({ keySelection: [...kept, ...inside] });
  };

  /** The frame-rounded time under the pointer on a track area. */
  const msAt = (area: HTMLElement, clientX: number) => {
    const box = area.getBoundingClientRect();
    const fraction = Math.min(1, Math.max(0, (clientX - box.left) / box.width));
    return roundToFrame(fromMs + fraction * length);
  };

  const openMenu = (event: React.MouseEvent) => {
    const target = event.target as HTMLElement;
    const key = target.closest<HTMLElement>("[data-key]");
    if (key) {
      const pick: KeyPickRow = {
        element: key.dataset.keyElement!,
        property: key.dataset.keyProperty!,
        segment: segment.id,
        at: Number(key.dataset.key),
      };
      if (!keySelection.some((p) => samePick(p, pick))) useEditor.setState({ keySelection: [pick] });
      setMenu({ kind: "key" });
      return;
    }
    const area = target.closest<HTMLElement>("[data-track-area]");
    if (area) {
      const [element, property] = area.dataset.trackArea!.split(":");
      setMenu({ kind: "track", element, property, ms: msAt(area, event.clientX) });
      return;
    }
    setMenu({ kind: "none" });
  };

  // The easing shared by every selected key, if they share one.
  const selectedEases = new Set(
    keySelection.flatMap((p) =>
      rows
        .filter((r) => r.element === p.element && r.property === p.property)
        .flatMap((r) => r.keys.filter((k) => k.at === p.at).map((k) => k.ease)),
    ),
  );
  const sharedEase = selectedEases.size === 1 ? [...selectedEases][0] : null;

  return (
    <Tooltip.Provider>
      <ContextMenu.Root modal={false}>
      <ContextMenu.Trigger asChild onContextMenu={openMenu}>
      <div
        ref={container}
        data-testid="tracks"
        className="relative select-none"
        onPointerDown={startBand}
        onPointerMove={(event) => {
          drag.move(event);
          moveBand(event);
        }}
        onPointerUp={(event) => {
          drag.end(event);
          finishBand(event);
        }}
        onDoubleClick={(event) => {
          // A press captures the pointer on this container, so the track is found by position.
          const under = document.elementsFromPoint(event.clientX, event.clientY);
          if (under.some((el) => (el as HTMLElement).dataset?.key !== undefined)) return;
          const area = under.find((el) => (el as HTMLElement).dataset?.trackArea) as HTMLElement | undefined;
          if (!area) return;
          const [element, property] = area.dataset.trackArea!.split(":");
          send({ type: "key_add_here", element, property, segment: segment.id, ms: msAt(area, event.clientX) });
        }}
        onPointerCancel={() => {
          drag.cancel();
          bandStart.current = null;
          setBand(null);
        }}
      >
        {timelineRows.map((entry) => {
          if (entry.kind === "header") {
            return (
              <TrackHeader key={`header.${entry.element}`} row={entry} fromMs={fromMs} toMs={toMs} onBandPointerDown={pressBand} />
            );
          }
          const row = entry.row;
          const first = Math.min(...row.keys.map((k) => k.at));
          return (
            <div
              key={`${row.element}.${row.property}`}
              data-track={`${row.element}.${row.property}`}
              className="grid items-center"
              style={{
                height: ROW_HEIGHT,
                gridTemplateColumns: `${LABEL_WIDTH}px minmax(0,1fr)`,
                paddingRight: TRACK_END_MARGIN,
              }}
            >
              <span
                className="truncate pr-[10px] text-[11.5px] text-neutral-300"
                style={{ paddingLeft: 6 + entry.depth * 12 + 14 }}
              >
                {row.property}
              </span>
              <div
                className="relative h-full"
                data-track-area={`${row.element}:${row.property}`}
              >
                {drag.view?.replaced
                  .filter((k) => k.element === row.element && k.property === row.property && shown(k.at))
                  .map((k) => (
                    // The key this drop would replace (FR-003): a ring behind the dragged marker.
                    <span
                      key={`replaced.${k.at}`}
                      data-replaced-key={k.at}
                      aria-hidden
                      className="pointer-events-none absolute top-1/2 h-[17px] w-[17px] rounded-full border-2 border-danger bg-danger/25"
                      style={{ left: `${pct(k.at)}%`, transform: "translate(-50%, -50%)" }}
                    />
                  ))}
                {row.keys.filter((info) => shown(info.at)).map((info) => (
                  <KeyMarker
                    key={info.at}
                    element={row.element}
                    property={row.property}
                    info={info}
                    left={pct(info.at)}
                    selected={isSelected(row, info.at)}
                    elementSelected={selectedElements.has(row.element)}
                    alive={row.alive}
                    first={info.at === first}
                    onPointerDown={(event) => pressKey(event, row, info.at)}
                  />
                ))}
              </div>
            </div>
          );
        })}
        {drag.view?.guide != null && (
          <div
            className="pointer-events-none absolute top-0 bottom-0 border-l border-dashed border-accent-300"
            style={{ left: `calc(${LABEL_WIDTH}px + (100% - ${LABEL_WIDTH + TRACK_END_MARGIN}px) * ${(drag.view.guide - fromMs) / length})` }}
          />
        )}
        {drag.view && (
          <span
            data-testid="drag-offset"
            className="pointer-events-none absolute top-0 right-[20px] rounded-[5px] border border-accent-700 bg-surface px-[6px] font-mono text-[10.5px] text-accent-200"
          >
            {drag.view.chip}
          </span>
        )}
        {span && span[1] > span[0] && handleRow >= 0 && !drag.view &&
          ([
            ["left", span[0], span[1]],
            ["right", span[1], span[0]],
          ] as const).map(([side, edge, about]) => (
            <div
              key={side}
              data-stretch={side}
              title="Alt-drag to stretch the selection"
              onPointerDown={(event) => pressStretch(event, edge, about)}
              className="absolute w-[4px] -translate-x-1/2 cursor-col-resize bg-accent-300"
              style={{
                top: handleRow * ROW_HEIGHT + (ROW_HEIGHT - 14) / 2,
                height: 14,
                left: `calc(${LABEL_WIDTH}px + (100% - ${LABEL_WIDTH + TRACK_END_MARGIN}px) * ${(edge - fromMs) / length} + ${side === "left" ? -8 : 8}px)`,
              }}
            />
          ))}
        {band && (
          <div
            data-testid="key-band"
            className="pointer-events-none absolute border border-accent-500 bg-accent-900/40"
            style={{
              left: Math.min(band.x0, band.x1),
              top: Math.min(band.y0, band.y1),
              width: Math.abs(band.x1 - band.x0),
              height: Math.abs(band.y1 - band.y0),
            }}
          />
        )}
      </div>
      </ContextMenu.Trigger>
      <ContextMenu.Portal>
        <ContextMenu.Content
          data-testid="timeline-menu"
          className="z-40 min-w-[200px] rounded-lg bg-surface p-1 text-[12.5px]"
          style={{ boxShadow: "var(--shadow-lg)" }}
        >
          {menu.kind === "key" && (
            <>
              <ContextMenu.Sub>
                <ContextMenu.SubTrigger className={itemClass}>
                  <span>Ease</span>
                  <span className="text-neutral-500">›</span>
                </ContextMenu.SubTrigger>
                <ContextMenu.Portal>
                  <ContextMenu.SubContent
                    className="z-40 min-w-[150px] rounded-lg bg-surface p-1 text-[12.5px]"
                    style={{ boxShadow: "var(--shadow-lg)" }}
                  >
                    {EASES.map((ease) => (
                      <ContextMenu.CheckboxItem
                        key={ease}
                        checked={sharedEase === ease}
                        className={itemClass}
                        onSelect={() =>
                          send({ type: "key_ease", picks: useEditor.getState().keySelection, ease })
                        }
                      >
                        <span>{ease}</span>
                        <ContextMenu.ItemIndicator className="text-accent-300">✓</ContextMenu.ItemIndicator>
                      </ContextMenu.CheckboxItem>
                    ))}
                  </ContextMenu.SubContent>
                </ContextMenu.Portal>
              </ContextMenu.Sub>
              <ContextMenu.Item
                className={itemClass}
                onSelect={() => send({ type: "key_delete", picks: useEditor.getState().keySelection })}
              >
                <span>Delete keyframe</span>
                <span className="font-mono text-[10.5px] text-neutral-500">Del</span>
              </ContextMenu.Item>
            </>
          )}
          {menu.kind === "track" && (
            <>
              <ContextMenu.Item
                className={itemClass}
                onSelect={() =>
                  send({
                    type: "key_add_here",
                    element: menu.element,
                    property: menu.property,
                    segment: segment.id,
                    ms: menu.ms,
                  })
                }
              >
                <span>Add keyframe here</span>
                <span className="font-mono text-[10.5px] text-neutral-500">double-click</span>
              </ContextMenu.Item>
              <ContextMenu.Item
                className={itemClass}
                onSelect={() =>
                  send({
                    type: "key_hold_here",
                    element: menu.element,
                    property: menu.property,
                    segment: segment.id,
                    ms: menu.ms,
                  })
                }
              >
                Hold previous value here
              </ContextMenu.Item>
              <ContextMenu.Item
                className={itemClass}
                onSelect={() => send({ type: "track_clear", element: menu.element, property: menu.property })}
              >
                Clear track in this segment
              </ContextMenu.Item>
            </>
          )}
          {menu.kind === "none" && (
            <ContextMenu.Item disabled className={itemClass}>
              No keyframe here
            </ContextMenu.Item>
          )}
        </ContextMenu.Content>
      </ContextMenu.Portal>
      </ContextMenu.Root>
    </Tooltip.Provider>
  );
}
