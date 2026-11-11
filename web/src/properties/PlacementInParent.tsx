import type { ChildPlacement } from "../connection/generated/ChildPlacement";
import { AlignGrid } from "./GroupSection";
import { panelEdit } from "./usePanelEdit";

const CHOICES = ["start", "center", "end", "group"];

/** How a child sits in its group (FR-023a, design addendum "Placement in parent"). */
export function PlacementInParent({
  id,
  view,
  readOnly,
}: {
  id: string;
  view: ChildPlacement;
  readOnly: boolean;
}) {
  if (view.mode === "explicit" && !view.parent_sized) return null;
  return (
    <section data-testid="placement-in-parent" className="flex flex-col gap-2 border-t border-divider pt-3">
      <div className="text-[11px] tracking-[.06em] text-neutral-400 uppercase">In {view.parent}</div>
      {view.mode === "in_run" ? (
        <div className="flex items-center gap-2 text-[12px]">
          <span className="text-neutral-400">across</span>
          <div data-testid="cross-axis" className="seg" role="radiogroup" aria-label="cross-axis alignment">
            {CHOICES.map((choice) => (
              <label key={choice} className="seg-opt" style={{ padding: "4px 8px", fontSize: 12 }}>
                <input
                  type="radio"
                  name={`cross-${id}`}
                  value={choice}
                  checked={view.cross_axis === choice}
                  disabled={readOnly}
                  onChange={() => panelEdit([id], { type: "child_align", choice, x: null, y: null })}
                />
                {choice}
              </label>
            ))}
          </div>
        </div>
      ) : view.parent_sized ? (
        <div className="flex flex-col gap-1 text-[12px]">
          <span className="text-neutral-400">align in parent</span>
          <AlignGrid
            targets={[id]}
            member="align_self"
            testId="align-in-parent"
            value={view.align_self ?? [0.5, 0.5]}
            editable={!readOnly}
            onDot={(x, y) => panelEdit([id], { type: "child_align", choice: null, x, y })}
          />
        </div>
      ) : null}
    </section>
  );
}
