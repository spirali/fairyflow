import { ArrowsOutIcon, CrosshairIcon, XIcon } from "@phosphor-icons/react";
import { type ReactNode, useEffect, useState } from "react";
import { actions } from "../app/actions";
import { send } from "../connection/client";
import type { ChildPlacement } from "../connection/generated/ChildPlacement";
import { useEditor } from "../connection/store";
import { INPUT } from "./fields/Field";
import { DOTS, dotFor } from "./GroupSection";
import { DotGrid } from "./DotGrid";
import { panelEdit } from "./usePanelEdit";

const CHOICES = ["start", "center", "end", "group", "stretch"];

/**
 * The Placement section: how an element sits in its parent (FR-023a, design addendum "Placement
 * in parent"): across a row or column, or aligned by fractions inside its parent (the slide at
 * the top level), or inside another target picked on the canvas or in the tree. Each change runs
 * `align_to`. Expand makes the element fill its parent (feature 025).
 */
export function PlacementInParent({
  id,
  view,
  readOnly,
}: {
  id: string;
  view: ChildPlacement;
  readOnly: boolean;
}) {
  if (view.mode === "in_run") {
    return (
      <Section parent={view.parent} readOnly={readOnly}>
        {/* The choices take the panel's whole width: beside the label they do not fit. */}
        <div className="flex flex-col gap-1 text-[12px]">
          <span className="text-neutral-400">across</span>
          <div data-testid="cross-axis" className="seg" role="radiogroup" aria-label="cross-axis alignment">
            {CHOICES.map((choice) => (
              <label key={choice} className="seg-opt flex-auto justify-center" style={{ padding: "4px 2px", fontSize: 12 }}>
                <input
                  type="radio"
                  name={`cross-${id}`}
                  value={choice}
                  checked={view.cross_axis === choice}
                  disabled={readOnly}
                  onChange={() => panelEdit([id], { type: "child_align", choice, x: null, y: null, to: null })}
                />
                {choice}
              </label>
            ))}
          </div>
        </div>
      </Section>
    );
  }
  return <AlignInside id={id} view={view} readOnly={readOnly} />;
}

function Section({ parent, readOnly, children }: { parent: string; readOnly: boolean; children: ReactNode }) {
  return (
    <section data-testid="placement-in-parent" className="flex flex-col gap-2 border-t border-divider pt-3">
      <div data-testid="placement-heading" className="text-[11px] tracking-[.06em] text-neutral-400 uppercase">
        Placement · {parent}
      </div>
      {children}
      <ExpandButton parent={parent} readOnly={readOnly} />
    </section>
  );
}

/** The palette's Expand, for the one element shown: the panel's element is the selection. */
function ExpandButton({ parent, readOnly }: { parent: string; readOnly: boolean }) {
  // What the core would accept for the selection (feature 024).
  useEditor((s) => s.panel?.layout_actions);
  const action = actions().find((a) => a.id === "element.expand");
  if (!action) return null;
  const enabled = action.enabled(useEditor.getState());
  return (
    <button
      type="button"
      data-testid="placement-expand"
      aria-label="Expand"
      title={enabled === true ? `Fills ${parent}, at its top left corner` : enabled}
      disabled={readOnly || enabled !== true}
      onClick={() => action.run()}
      className="btn btn-secondary h-[24px] self-start px-2 text-[11.5px]"
    >
      <ArrowsOutIcon size={12} /> Expand
    </button>
  );
}

function AlignInside({ id, view, readOnly }: { id: string; view: ChildPlacement; readOnly: boolean }) {
  // The element aligned inside: `null` for the parent, or one picked here.
  const [to, setTo] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const picking = useEditor((s) => s.pick !== null);
  useEffect(() => {
    setTo(null);
    setError(null);
    // A new element starts aligned inside its parent.
  }, [id]);

  // The fractions shown belong to the parent; another target has none yet.
  const value = to === null ? view.align_self : null;
  // Without a target, a group whose box is made from its children cannot be aligned in.
  const blocked = to === null && !view.parent_sized;
  const editable = !readOnly && !blocked;

  const align = (x: number | null, y: number | null) =>
    panelEdit([id], { type: "child_align", choice: null, x, y, to });

  const stopPicking = () => {
    if (useEditor.getState().pick) {
      useEditor.setState({ pick: null });
      send({ type: "pick_mode", on: false });
    }
  };
  const pick = () => {
    setError(null);
    useEditor.setState({
      pick: {
        onPick: (reference) => {
          if (reference === id || reference.startsWith(`${id}.`)) {
            setError("An element cannot be aligned inside itself.");
            return;
          }
          const next = reference === view.parent ? null : reference;
          setTo(next);
          // An alignment already shown moves to the new target at once.
          if (value) panelEdit([id], { type: "child_align", choice: null, x: value[0], y: value[1], to: next });
        },
      },
    });
    send({ type: "pick_mode", on: true });
  };
  useEffect(() => stopPicking, []);

  return (
    <Section parent={view.parent} readOnly={readOnly}>
      <div className="grid items-start gap-x-2 gap-y-2 text-[12px]" style={{ gridTemplateColumns: "44px 1fr" }}>
        <span className="pt-[4px] text-neutral-400">align</span>
        <div className="flex items-start gap-3">
          <DotGrid
            testId="align-in-parent"
            value={value ? dotFor(value[0], value[1]) : null}
            disabled={!editable}
            onPick={(name) => align(...DOTS[name])}
          />
          <div className="grid min-w-0 flex-1 grid-cols-2 gap-1">
            {[0, 1].map((i) => (
              <FractionField
                key={i}
                testId={`align-in-parent-${i ? "fy" : "fx"}`}
                label={i ? "fy" : "fx"}
                value={value ? value[i] : null}
                editable={editable}
                // Both axes go together, so the other one stays aligned.
                onCommit={(n) => (i ? align(value ? value[0] : null, n) : align(n, value ? value[1] : null))}
              />
            ))}
          </div>
        </div>

        <span className="pt-[4px] text-neutral-400">to</span>
        <div className="flex min-w-0 flex-col gap-1">
          <div className="flex min-w-0 items-center gap-2">
            <span
              data-testid="align-target"
              className={`${INPUT} flex items-center font-mono text-[11px] ${
                picking ? "border-accent text-accent" : "border-divider"
              }`}
            >
              {picking ? "click a target…" : (to ?? `${view.parent} (parent)`)}
            </span>
            <button
              type="button"
              data-testid="align-pick"
              disabled={readOnly}
              aria-pressed={picking}
              onClick={() => (picking ? stopPicking() : pick())}
              className={`btn btn-secondary h-[24px] shrink-0 px-2 text-[11.5px] ${picking ? "border-accent text-accent" : ""}`}
            >
              {picking ? (
                "Cancel"
              ) : (
                <>
                  <CrosshairIcon size={12} /> Pick
                </>
              )}
            </button>
            {to !== null && !picking && (
              <button
                type="button"
                data-testid="align-target-reset"
                aria-label="Align in the parent"
                title="Align in the parent"
                disabled={readOnly}
                onClick={() => setTo(null)}
                className="text-neutral-400 hover:text-neutral-100"
              >
                <XIcon size={12} />
              </button>
            )}
          </div>
          {picking && (
            <span className="text-[11px] text-neutral-400">
              Click an element on the canvas or in the tree, or an empty part of the slide. Esc stops.
            </span>
          )}
          {blocked && (
            <span data-testid="align-blocked" className="text-[11px] text-neutral-400">
              {view.parent} has no fixed size, so its box is made from its children: give it w and h,
              or pick another target.
            </span>
          )}
          {error && <span className="text-[11px] text-danger">{error}</span>}
        </div>
      </div>
    </Section>
  );
}

/** A fraction typed by hand; it commits on Enter or when leaving the field. */
function FractionField({
  testId,
  label,
  value,
  editable,
  onCommit,
}: {
  testId: string;
  label: string;
  value: number | null;
  editable: boolean;
  onCommit: (n: number) => void;
}) {
  const shown = value === null ? "" : String(value);
  const [text, setText] = useState(shown);
  useEffect(() => setText(shown), [shown]);
  const commit = () => {
    const n = Number(text.trim().replace(",", "."));
    if (text.trim() === "" || !Number.isFinite(n)) return setText(shown);
    if (n !== value) onCommit(n);
  };
  return (
    <label className="flex min-w-0 items-center gap-1">
      <span className="text-neutral-400">{label}</span>
      <input
        data-testid={testId}
        inputMode="decimal"
        aria-label={label}
        readOnly={!editable}
        value={text}
        placeholder="—"
        className={`${INPUT} border-divider ${editable ? "" : "text-neutral-400"}`}
        onChange={(event) => setText(event.target.value)}
        onBlur={commit}
        onKeyDown={(event) => {
          if (event.key === "Enter") commit();
          if (event.key === "Escape") setText(shown);
        }}
      />
    </label>
  );
}
