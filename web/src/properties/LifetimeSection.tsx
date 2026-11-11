import { send } from "../connection/client";
import type { Fade } from "../connection/generated/Fade";
import type { LifetimeView } from "../connection/generated/LifetimeView";
import type { SegmentRef } from "../connection/generated/SegmentRef";
import { FieldNote, INPUT, inputBorder, useTextCommit } from "./fields/Field";
import { parseNumber } from "./fields/format";

function segmentLabel(segment: SegmentRef): string {
  return `seg ${segment.index + 1}${segment.cue ? ` · ${segment.cue}` : ""}`;
}

function fadeText(fade: Fade): string {
  if (fade.type === "seconds") return String(fade.value);
  if (fade.type === "custom") return "custom";
  return "none";
}

/** One side of the fade, in seconds; "none" or empty removes it (US4 scenario 5). */
function FadeField({ id, side, fade, readOnly }: { id: string; side: "in" | "out"; fade: Fade; readOnly: boolean }) {
  const custom = fade.type === "custom";
  const { state, dispatch, text, commit, onKeyDown } = useTextCommit(
    [id],
    (typed) => {
      const trimmed = typed.trim().replace(/s$/, "");
      if (trimmed === "" || trimmed === "none") return { type: "fade", side, seconds: null };
      const seconds = parseNumber(trimmed);
      // Anything else goes to the server as typed, so its message explains the problem.
      if (seconds === null) return { type: "set", member: `fade_${side}`, value: typed };
      return { type: "fade", side, seconds };
    },
    fadeText(fade),
  );
  return (
    <label className="flex min-w-0 flex-1 flex-col gap-[2px]">
      <span className="flex items-center gap-1">
        <span className="text-[11px] text-neutral-500">{side}</span>
        <input
          data-testid={`fade-${side}`}
          aria-label={`fade ${side}`}
          readOnly={readOnly || custom}
          title={custom ? "opacity is animated otherwise; edit the opacity row" : undefined}
          value={text}
          className={`${INPUT} ${inputBorder(state.error)} ${custom ? "text-neutral-500" : ""}`}
          onChange={(event) => dispatch({ type: "type", text: event.target.value })}
          onBlur={commit}
          onKeyDown={onKeyDown}
        />
      </span>
      <FieldNote error={state.error} hint={null} />
    </label>
  );
}

/** The Lifetime section of the mock: born, dies, fade and the four buttons (FR-019). */
export function LifetimeSection({ id, view, readOnly }: { id: string; view: LifetimeView; readOnly: boolean }) {
  const born = view.born?.index ?? null;
  const dies = view.dies?.index ?? null;
  const here = view.playhead_segment;
  const setLifetime = (from: number | null, to: number | null) =>
    send({ type: "set_lifetime", id, from, to });
  return (
    <section data-testid="lifetime" className="flex flex-col gap-2 border-t border-divider pt-3">
      <div className="text-[11px] tracking-[.06em] text-neutral-400 uppercase">Lifetime</div>
      <div className="grid items-center gap-[6px] text-[12px]" style={{ gridTemplateColumns: "52px minmax(0,1fr)" }}>
        <span className="text-neutral-400">born</span>
        <select
          data-testid="lifetime-born"
          aria-label="born"
          disabled={readOnly}
          value={born ?? ""}
          className={`${INPUT} border-divider`}
          onChange={(event) => setLifetime(event.target.value === "" ? null : Number(event.target.value), dies)}
        >
          <option value="">start</option>
          {view.segments.map((segment) => (
            <option key={segment.index} value={segment.index}>
              {segmentLabel(segment)}
            </option>
          ))}
        </select>
        <span className="text-neutral-400">dies</span>
        <select
          data-testid="lifetime-dies"
          aria-label="dies"
          disabled={readOnly}
          value={dies ?? ""}
          className={`${INPUT} border-divider`}
          onChange={(event) => setLifetime(born, event.target.value === "" ? null : Number(event.target.value))}
        >
          <option value="">end</option>
          {view.segments.map((segment) => (
            <option key={segment.index} value={segment.index}>
              end of {segmentLabel(segment)}
            </option>
          ))}
        </select>
        <span className="text-neutral-400">fade</span>
        <div className="flex min-w-0 gap-2">
          <FadeField id={id} side="in" fade={view.fade_in} readOnly={readOnly} />
          <FadeField id={id} side="out" fade={view.fade_out} readOnly={readOnly} />
        </div>
      </div>
      <div className="flex flex-wrap gap-[6px]">
        <button
          type="button"
          data-testid="born-here-fade"
          disabled={readOnly}
          className="btn btn-primary"
          style={{ height: 24, padding: "0 10px", fontSize: 11.5 }}
          onClick={() => send({ type: "born_here", fade: true })}
        >
          Born here + fade
        </button>
        <button
          type="button"
          data-testid="born-here"
          disabled={readOnly}
          className="btn btn-secondary"
          style={{ height: 24, padding: "0 10px", fontSize: 11.5 }}
          onClick={() => send({ type: "born_here", fade: false })}
        >
          Born here
        </button>
        <button
          type="button"
          data-testid="dies-here"
          disabled={readOnly}
          className="btn btn-secondary"
          style={{ height: 24, padding: "0 10px", fontSize: 11.5 }}
          onClick={() => setLifetime(born, here)}
        >
          Dies here
        </button>
        <button
          type="button"
          data-testid="always"
          disabled={readOnly}
          className="btn btn-secondary"
          style={{ height: 24, padding: "0 10px", fontSize: 11.5 }}
          onClick={() => setLifetime(null, null)}
        >
          Always
        </button>
      </div>
    </section>
  );
}
