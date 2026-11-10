import { send } from "../connection/client";
import { useEditor } from "../connection/store";

/** Keeps a keyframe at the very end of the segment fully visible. */
export const TRACK_END_MARGIN = 16;

/** Read-only rows: one per animated property, with a marker per keyframe. */
export function Tracks({ length }: { length: number }) {
  const rows = useEditor((s) => s.tracks);
  const selection = useEditor((s) => s.selection);
  const segment = useEditor((s) => s.segments[s.currentSegment]);
  if (rows.length === 0) {
    return <p className="px-[10px] py-2 text-[12px] text-neutral-500">No keyframes in this segment</p>;
  }
  return (
    <>
      {rows.map((row) => (
        <div
          key={`${row.element}.${row.property}`}
          data-track={`${row.element}.${row.property}`}
          className="grid h-[24px] items-center"
          style={{ gridTemplateColumns: "150px minmax(0,1fr)", paddingRight: TRACK_END_MARGIN }}
        >
          <span className="truncate px-[10px] text-[11.5px] text-neutral-300">
            {row.label} · {row.property}
          </span>
          <div className="relative h-full">
            {row.keys.map((ms) => (
              <button
                key={ms}
                type="button"
                data-key={ms}
                aria-label={`Keyframe at ${(ms / 1000).toFixed(2)} s`}
                onClick={() => send({ type: "seek", segment: segment.id, ms })}
                className={`absolute top-1/2 h-[9px] w-[9px] cursor-pointer ${
                  selection.includes(row.element) ? "bg-accent" : "bg-neutral-500"
                }`}
                style={{
                  left: `${(ms / length) * 100}%`,
                  transform: "translate(-50%, -50%) rotate(45deg)",
                }}
              />
            ))}
          </div>
        </div>
      ))}
    </>
  );
}
