import { CrosshairIcon, XIcon } from "@phosphor-icons/react";
import { Popover } from "radix-ui";
import { type ReactNode, useEffect, useState } from "react";
import { send } from "../connection/client";
import type { RelationView } from "../connection/generated/RelationView";
import { useEditor } from "../connection/store";
import { FieldNote, INPUT, inputBorder, NumberField, useTextCommit } from "./fields/Field";
import { Marker } from "./Marker";
import { panelEdit, useField } from "./usePanelEdit";

/** When the last pick happened: the tree takes focus just after its click, which must not close the popover. */
let lastPick = 0;

const GRID = [
  ["top_left", "top", "top_right"],
  ["left", "center", "right"],
  ["bottom_left", "bottom", "bottom_right"],
];

/** A 3×3 grid of dots; the chosen one is solid (design 7c). */
export function DotGrid({
  value,
  onPick,
  disabled,
  testId,
}: {
  value: string | null;
  onPick: (name: string) => void;
  disabled?: boolean;
  testId: string;
}) {
  return (
    <div data-testid={testId} className="grid w-[54px] grid-cols-3 gap-[6px] p-[2px]">
      {GRID.flat().map((name) => (
        <button
          key={name}
          type="button"
          disabled={disabled}
          data-anchor={name}
          aria-label={name}
          aria-pressed={value === name}
          title={name}
          onClick={() => onPick(name)}
          className={`h-[10px] w-[10px] rounded-full border ${
            value === name ? "border-accent bg-accent" : "border-neutral-500 hover:border-accent"
          }`}
        />
      ))}
    </div>
  );
}

/**
 * The relation popover of design 7c: reference with Pick, anchor grid, offset, raw expression,
 * and Bake / Go to ref / Done. Every change runs as one console command.
 */
export function RelationPopover({
  id,
  relation,
  open,
  onOpenChange,
  readOnly,
  trigger,
  startPicking = false,
}: {
  id: string;
  relation: RelationView;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  readOnly: boolean;
  trigger: ReactNode;
  startPicking?: boolean;
}) {
  const own = relation.own_anchor;
  const [state, dispatch] = useField();
  const picking = useEditor((s) => s.pick !== null);
  const [pickError, setPickError] = useState<string | null>(null);
  const isNew = relation.reference === "";

  const change = (patch: { anchor?: string; reference?: string }) =>
    dispatch({
      type: "commit",
      request: panelEdit([id], {
        type: "relation",
        own,
        anchor: patch.anchor ?? (isNew ? "center" : null),
        reference: patch.reference ?? null,
        offset: null,
      }),
    });

  const pick = () => {
    setPickError(null);
    useEditor.setState({
      pick: {
        onPick: (reference) => {
          lastPick = performance.now();
          // An element cannot be relative to itself (FR-016); a cycle is refused by the server
          // and shown under the expression.
          if (reference === id || reference.startsWith(`${id}.`)) {
            setPickError("An element cannot be relative to itself.");
            return;
          }
          change({ reference });
        },
      },
    });
    send({ type: "pick_mode", on: true });
  };
  const stopPicking = () => {
    if (useEditor.getState().pick) {
      useEditor.setState({ pick: null });
      send({ type: "pick_mode", on: false });
    }
  };

  useEffect(() => {
    if (open && startPicking && !readOnly) pick();
    // Pick starts once, when the popover opens for "make relative".
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") stopPicking();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open]);

  const offsetMember = own === "end" ? "end_offset" : own === "start" ? "start_offset" : "offset";
  const error = relation.error;

  return (
    <Popover.Root
      open={open}
      onOpenChange={(next) => {
        if (!next) stopPicking();
        onOpenChange(next);
      }}
    >
      <Popover.Trigger asChild>{trigger}</Popover.Trigger>
      <Popover.Portal>
        <Popover.Content
          side="left"
          align="start"
          sideOffset={10}
          data-testid="relation-popover"
          // Escape while picking only stops picking (FR-016).
          onEscapeKeyDown={(event) => {
            if (useEditor.getState().pick) {
              event.preventDefault();
              stopPicking();
            }
          }}
          // Picking clicks the canvas and the tree, which must not close the popover.
          onInteractOutside={(event) => {
            if (useEditor.getState().pick || performance.now() - lastPick < 500) event.preventDefault();
          }}
          className={`z-50 flex w-[340px] flex-col gap-[10px] rounded-[14px] border bg-surface p-3 text-[12px] ${
            error ? (error.type === "cycle" ? "border-danger" : "border-warning") : "border-transparent"
          }`}
          style={{ boxShadow: "var(--shadow-lg)" }}
        >
          <header className="flex items-center gap-2">
            <span className="font-mono text-[12px] text-neutral-100">
              {id}.{own}
            </span>
            <span className="tag tag-accent">relation</span>
            <Popover.Close asChild>
              <button type="button" aria-label="Close" className="ml-auto text-neutral-400 hover:text-neutral-100">
                <XIcon size={14} />
              </button>
            </Popover.Close>
          </header>

          {error?.type === "cycle" && (
            <div data-testid="relation-error" className="flex flex-col gap-1 text-danger">
              <span className="font-mono text-[11px]">{error.path.join(" → ")}</span>
            </div>
          )}
          {error?.type === "dead_reference" && (
            <div data-testid="relation-error" className="text-warning">
              ⚠ {relation.reference} is not alive in this segment · holding last known position
            </div>
          )}

          <div className="grid items-center gap-x-2 gap-y-[10px]" style={{ gridTemplateColumns: "56px 1fr" }}>
            <span className="text-neutral-400">ref</span>
            <div className="flex min-w-0 items-center gap-2">
              <span
                data-testid="relation-reference"
                className={`${INPUT} flex items-center font-mono text-[11px] ${
                  picking ? "border-accent text-accent" : "border-divider"
                }`}
              >
                {picking ? "click a target…" : relation.reference || "—"}
              </span>
              <button
                type="button"
                data-testid="relation-pick"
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
            </div>
            {picking && (
              <span data-testid="pick-hint" className="col-span-2 text-[11px] text-neutral-400">
                Click an element, tag or code line on the canvas or in the tree, or an empty part of
                the slide for the slide itself. Esc stops picking.
              </span>
            )}
            {pickError && (
              <span data-testid="pick-error" className="col-span-2 text-[11px] text-danger">
                {pickError}
              </span>
            )}

            <span className="text-neutral-400">anchor</span>
            <div className="flex items-center gap-3">
              <DotGrid
                testId="relation-anchors"
                value={isNew ? null : relation.anchor}
                disabled={readOnly || isNew}
                onPick={(anchor) => change({ anchor })}
              />
              <div className="flex flex-col gap-1">
                {relation.allowed_anchors
                  .filter((a) => !GRID.flat().includes(a))
                  .map((anchor) => (
                    <button
                      key={anchor}
                      type="button"
                      data-anchor={anchor}
                      disabled={readOnly || isNew}
                      onClick={() => change({ anchor })}
                      className={`btn btn-secondary h-[20px] px-2 text-[11px] ${
                        relation.anchor === anchor ? "border-accent text-accent" : ""
                      }`}
                    >
                      {anchor}
                    </button>
                  ))}
              </div>
            </div>

            <span className="text-neutral-400">offset</span>
            <div className="flex items-center gap-2">
              {[0, 1].map((i) => (
                <div key={i} className="w-[70px]">
                  <NumberField
                    targets={[id]}
                    member={`${offsetMember}-${i ? "dy" : "dx"}`}
                    commitMember={offsetMember}
                    testId={`relation-offset-${i ? "dy" : "dx"}`}
                    value={isNew ? null : relation.offset[i]}
                    state={relation.offset_state}
                    editable={!readOnly && !isNew}
                    toValue={(n) => (i ? [relation.offset[0], n] : [n, relation.offset[1]])}
                  />
                </div>
              ))}
              <Marker state={relation.offset_state} id={id} member={own === "end" ? "end" : "offset"} />
            </div>

            <span className="text-neutral-400">expr</span>
            <ExpressionField id={id} own={own} expression={relation.expression} readOnly={readOnly} />
          </div>

          <FieldNote error={state.error} hint={null} />

          <footer className="flex items-center gap-2">
            <button
              type="button"
              data-testid="relation-bake"
              disabled={readOnly || isNew}
              className="btn btn-secondary h-[24px] px-2 text-[11.5px]"
              onClick={() => {
                panelEdit([id], { type: "bake", own });
                onOpenChange(false);
              }}
            >
              Bake to absolute
            </button>
            {error?.type === "cycle" && (
              <button
                type="button"
                className="btn btn-ghost h-[24px] text-[11.5px]"
                onClick={() => send({ type: "select", ids: [id, ...(relation.reference_id ? [relation.reference_id] : [])] })}
              >
                select both
              </button>
            )}
            <button
              type="button"
              data-testid="relation-go-to-ref"
              disabled={!relation.reference_id}
              className="btn btn-ghost h-[24px] text-[11.5px]"
              onClick={() => relation.reference_id && send({ type: "select", ids: [relation.reference_id] })}
            >
              Go to ref
            </button>
            <Popover.Close asChild>
              <button type="button" className="btn btn-primary ml-auto h-[24px] px-3 text-[11.5px]">
                Done
              </button>
            </Popover.Close>
          </footer>
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
}

/** The raw expression, editable as console text (FR-015). */
function ExpressionField({
  id,
  own,
  expression,
  readOnly,
}: {
  id: string;
  own: string;
  expression: string;
  readOnly: boolean;
}) {
  const { state, dispatch, text, commit, onKeyDown } = useTextCommit(
    [id],
    (typed) => ({ type: "expression", own, text: typed }),
    expression,
  );
  return (
    <div className="flex min-w-0 flex-col gap-[2px]">
      <input
        data-testid="relation-expression"
        aria-label="expression"
        readOnly={readOnly}
        value={text}
        spellCheck={false}
        className={`${INPUT} ${inputBorder(state.error)} bg-bg font-mono text-[10.5px]`}
        onChange={(event) => dispatch({ type: "type", text: event.target.value })}
        onBlur={commit}
        onKeyDown={onKeyDown}
      />
      <FieldNote error={state.error} hint={null} />
    </div>
  );
}
