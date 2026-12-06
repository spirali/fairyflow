import { send } from "../connection/client";
import type { Fade } from "../connection/generated/Fade";
import type { LifetimeMixed } from "../connection/generated/LifetimeMixed";
import type { LifetimeView } from "../connection/generated/LifetimeView";
import type { SegmentRef } from "../connection/generated/SegmentRef";
import type { Wipe } from "../connection/generated/Wipe";
import { FieldNote, INPUT, inputBorder, useTextCommit } from "./fields/Field";
import { parseNumber } from "./fields/format";
import { panelEdit } from "./usePanelEdit";

function segmentLabel(segment: SegmentRef): string {
  return `seg ${segment.index + 1}${segment.cue ? ` · ${segment.cue}` : ""}`;
}

/** The value a select shows when the selected elements differ. */
const MIXED = "mixed";

function fadeText(fade: Fade): string {
  if (fade.type === "seconds") return String(fade.value);
  if (fade.type === "custom") return "custom";
  return "none";
}

/** One side of the fade, in seconds; "none" or empty removes it (US4 scenario 5). */
function FadeField({
  ids,
  side,
  fade,
  mixed,
  readOnly,
}: {
  ids: string[];
  side: "in" | "out";
  fade: Fade;
  mixed: boolean;
  readOnly: boolean;
}) {
  const custom = !mixed && fade.type === "custom";
  const { state, dispatch, text, commit, onKeyDown } = useTextCommit(
    ids,
    (typed) => {
      const trimmed = typed.trim().replace(/s$/, "");
      if (trimmed === "" || trimmed === "none") return { type: "fade", side, seconds: null };
      const seconds = parseNumber(trimmed);
      // Anything else goes to the server as typed, so its message explains the problem.
      if (seconds === null) return { type: "set", member: `fade_${side}`, value: typed };
      return { type: "fade", side, seconds };
    },
    mixed ? "" : fadeText(fade),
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
          placeholder={mixed ? MIXED : undefined}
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

const WIPE_DIRECTIONS = ["right", "left", "down", "up", "center-x", "center-y", "center"];
/** The length a wipe gets when a direction is first chosen. */
const DEFAULT_WIPE_SECONDS = 0.3;

/** One side of the wipe: a direction (or none) and its length in seconds. */
function WipeRow({
  ids,
  side,
  wipe,
  mixed,
  readOnly,
}: {
  ids: string[];
  side: "in" | "out";
  wipe: Wipe;
  mixed: boolean;
  readOnly: boolean;
}) {
  const custom = !mixed && wipe.kind === "custom";
  const chosen = wipe.kind === "wipe" ? (wipe.direction ?? "") : "";
  const seconds = mixed ? DEFAULT_WIPE_SECONDS : (wipe.seconds ?? DEFAULT_WIPE_SECONDS);
  const choose = (direction: string, length: number) =>
    panelEdit(ids, { type: "wipe", side, direction: direction === "" ? null : direction, seconds: length });
  const { state, dispatch, text, commit, onKeyDown } = useTextCommit(
    ids,
    (typed) => {
      const trimmed = typed.trim().replace(/s$/, "");
      const length = parseNumber(trimmed);
      // Anything else goes to the server as typed, so its message explains the problem.
      if (length === null) return { type: "set", member: `wipe_${side}`, value: typed };
      return { type: "wipe", side, direction: chosen, seconds: length };
    },
    String(seconds),
  );
  const hint = custom ? "clip is animated otherwise; edit its keys" : undefined;
  return (
    <>
      <span className="text-neutral-400">wipe {side}</span>
      <div className="flex min-w-0 flex-col gap-[2px]">
        <div className="flex min-w-0 gap-2">
          <select
            data-testid={`wipe-${side}`}
            aria-label={`wipe ${side}`}
            disabled={readOnly || custom}
            title={hint}
            value={mixed ? MIXED : custom ? "custom" : chosen}
            className={`${INPUT} ${inputBorder(state.error)} ${custom ? "text-neutral-500" : ""}`}
            onChange={(event) => choose(event.target.value, seconds)}
          >
            {mixed && (
              <option value={MIXED} disabled>
                {MIXED}
              </option>
            )}
            <option value="">none</option>
            {custom && (
              <option value="custom" disabled>
                custom
              </option>
            )}
            {WIPE_DIRECTIONS.map((direction) => (
              <option key={direction} value={direction}>
                {direction}
              </option>
            ))}
          </select>
          {!mixed && wipe.kind === "wipe" && (
            <input
              data-testid={`wipe-${side}-seconds`}
              aria-label={`wipe ${side} seconds`}
              readOnly={readOnly}
              value={text}
              className={`${INPUT} w-[64px] shrink-0 ${inputBorder(state.error)}`}
              onChange={(event) => dispatch({ type: "type", text: event.target.value })}
              onBlur={commit}
              onKeyDown={onKeyDown}
            />
          )}
        </div>
        <FieldNote error={state.error} hint={null} />
      </div>
    </>
  );
}

const NOT_MIXED: LifetimeMixed = {
  born: false,
  dies: false,
  fade_in: false,
  fade_out: false,
  wipe_in: false,
  wipe_out: false,
};

/**
 * The Lifetime section of the mock: born, dies, fade and the four buttons (FR-019), for one
 * element or several; where several differ (`mixed`), the field shows "mixed".
 */
export function LifetimeSection({
  ids,
  view,
  mixed = NOT_MIXED,
  readOnly,
}: {
  ids: string[];
  view: LifetimeView;
  mixed?: LifetimeMixed;
  readOnly: boolean;
}) {
  const born = view.born?.index ?? null;
  const dies = view.dies?.index ?? null;
  const here = view.playhead_segment;
  // Segment numbers in the console count from 1.
  const setEnd = (member: "born" | "dies", index: number | null) =>
    panelEdit(ids, { type: "set", member, value: index === null ? null : index + 1 });
  const setBorn = (index: number | null) =>
    ids.length === 1 ? send({ type: "set_lifetime", id: ids[0], from: index, to: dies }) : setEnd("born", index);
  const setDies = (index: number | null) =>
    ids.length === 1 ? send({ type: "set_lifetime", id: ids[0], from: born, to: index }) : setEnd("dies", index);
  const always = () =>
    ids.length === 1
      ? send({ type: "set_lifetime", id: ids[0], from: null, to: null })
      : panelEdit(ids, { type: "always" });
  const segmentIndex = (value: string) => (value === "" ? null : Number(value));
  return (
    <section data-testid="lifetime" className="flex flex-col gap-2 border-t border-divider pt-3">
      {/* The Lifetime tab names this section (feature 012 design addendum). */}
      <div className="grid items-center gap-[6px] text-[12px]" style={{ gridTemplateColumns: "52px minmax(0,1fr)" }}>
        <span className="text-neutral-400">born</span>
        <select
          data-testid="lifetime-born"
          aria-label="born"
          disabled={readOnly}
          value={mixed.born ? MIXED : (born ?? "")}
          className={`${INPUT} border-divider`}
          onChange={(event) => setBorn(segmentIndex(event.target.value))}
        >
          {mixed.born && (
            <option value={MIXED} disabled>
              {MIXED}
            </option>
          )}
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
          value={mixed.dies ? MIXED : (dies ?? "")}
          className={`${INPUT} border-divider`}
          onChange={(event) => setDies(segmentIndex(event.target.value))}
        >
          {mixed.dies && (
            <option value={MIXED} disabled>
              {MIXED}
            </option>
          )}
          <option value="">end</option>
          {view.segments.map((segment) => (
            <option key={segment.index} value={segment.index}>
              end of {segmentLabel(segment)}
            </option>
          ))}
        </select>
        <span className="text-neutral-400">fade</span>
        <div className="flex min-w-0 gap-2">
          <FadeField ids={ids} side="in" fade={view.fade_in} mixed={mixed.fade_in} readOnly={readOnly} />
          <FadeField ids={ids} side="out" fade={view.fade_out} mixed={mixed.fade_out} readOnly={readOnly} />
        </div>
        <WipeRow ids={ids} side="in" wipe={view.wipe_in} mixed={mixed.wipe_in} readOnly={readOnly} />
        <WipeRow ids={ids} side="out" wipe={view.wipe_out} mixed={mixed.wipe_out} readOnly={readOnly} />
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
          onClick={() => setDies(here)}
        >
          Dies here
        </button>
        <button
          type="button"
          data-testid="always"
          disabled={readOnly}
          className="btn btn-secondary"
          style={{ height: 24, padding: "0 10px", fontSize: 11.5 }}
          onClick={always}
        >
          Always
        </button>
      </div>
    </section>
  );
}
