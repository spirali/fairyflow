import { CaretDownIcon, CaretRightIcon, RectangleIcon } from "@phosphor-icons/react";
import { send } from "../connection/client";
import { useEditor } from "../connection/store";
import { KIND_ICONS } from "../elements/ElementTree";
import { type HeaderRow, bandOf } from "./rows";
import { LABEL_WIDTH, ROW_HEIGHT, TRACK_END_MARGIN } from "./trackLayout";

/** Folds or unfolds a header row: in the tree for a collapsed group, else the timeline's own fold. */
export function toggleHeader(row: HeaderRow): void {
  const state = useEditor.getState();
  if (row.group) {
    const next = new Set(state.treeCollapsed);
    next.delete(row.element);
    useEditor.setState({ treeCollapsed: next });
    return;
  }
  const next = new Set(state.tracksFolded);
  if (next.has(row.element)) next.delete(row.element);
  else next.add(row.element);
  useEditor.setState({ tracksFolded: next });
}

export function selectElement(id: string): void {
  send({ type: "select", ids: [id] });
}

/** An element's header row: a fold caret, its icon and name, and a ◇ at each key time.
 * Folded, it shows a band from the first to the last key, which drags them all (design addendum). */
export function TrackHeader({
  row,
  fromMs,
  toMs,
  onBandPointerDown,
}: {
  row: HeaderRow;
  fromMs: number;
  toMs: number;
  onBandPointerDown: (event: React.PointerEvent<HTMLDivElement>, row: HeaderRow) => void;
}) {
  const KindIcon = KIND_ICONS[row.elementKind] ?? RectangleIcon;
  const band = row.folded ? bandOf(row) : null;
  const percent = (ms: number) => ((ms - fromMs) / (toMs - fromMs)) * 100;
  return (
    <div
      data-track-header={row.element}
      data-folded={row.folded || undefined}
      className="grid items-center"
      style={{ height: ROW_HEIGHT, gridTemplateColumns: `${LABEL_WIDTH}px minmax(0,1fr)`, paddingRight: TRACK_END_MARGIN }}
    >
      <span className="flex min-w-0 items-center gap-1 pr-2" style={{ paddingLeft: 6 + row.depth * 12 }}>
        <button
          type="button"
          aria-label={row.folded ? `Expand ${row.label}` : `Collapse ${row.label}`}
          onPointerDown={(event) => event.stopPropagation()}
          onClick={() => toggleHeader(row)}
          className="grid h-[16px] w-[14px] place-items-center text-neutral-500"
        >
          {row.folded ? <CaretRightIcon size={10} /> : <CaretDownIcon size={10} />}
        </button>
        <KindIcon size={12} className="shrink-0 text-neutral-400" />
        <span className="truncate text-[11.5px] font-medium text-neutral-200">{row.label}</span>
        {row.group && <span className="shrink-0 text-[10.5px] text-neutral-500">· {row.trackCount} tracks</span>}
      </span>
      <div className="relative h-full">
        {band && (
          <div
            data-band={row.element}
            onPointerDown={(event) => onBandPointerDown(event, row)}
            className="absolute top-1/2 h-[12px] -translate-y-1/2 cursor-grab rounded-[4px] border border-accent-800 bg-accent-900 hover:border-accent-500 active:cursor-grabbing"
            style={{
              left: `calc(${percent(band[0])}% - 4px)`,
              width: `calc(${percent(band[1]) - percent(band[0])}% + 8px)`,
            }}
          />
        )}
        {row.times.filter((at) => at >= fromMs - 1 && at <= toMs + 1).map((at) => (
          <span
            key={at}
            data-summary-key={at}
            className="pointer-events-none absolute top-1/2 h-[5px] w-[5px] border border-neutral-400"
            style={{ left: `${percent(at)}%`, transform: "translate(-50%, -50%) rotate(45deg)" }}
          />
        ))}
      </div>
    </div>
  );
}
