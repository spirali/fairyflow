import { XIcon } from "@phosphor-icons/react";
import { type ReactNode, useEffect } from "react";
import { useEditor } from "../connection/store";
import { DANGER } from "../elements/FileStatus";
import { applyPopover, closePopover, updateGrid, updateStagger } from "./popoverState";

const FIELD =
  "h-[24px] min-w-0 rounded-sm border border-neutral-700 bg-bg px-[6px] text-[12px] text-neutral-100 outline-none focus:border-accent";
const BUTTON = { height: 24, padding: "0 10px", fontSize: 11.5 };

function Row({ label, children }: { label: string; children: ReactNode }) {
  return (
    <>
      <span className="text-neutral-400">{label}</span>
      <div className="flex min-w-0 items-center gap-1">{children}</div>
    </>
  );
}

function NumberField({
  label,
  value,
  min,
  onChange,
}: {
  label: string;
  value: number;
  min: number;
  onChange: (value: number) => void;
}) {
  return (
    <input
      aria-label={label}
      type="number"
      min={min}
      value={value}
      onChange={(event) => {
        const next = Number(event.target.value);
        if (event.target.value !== "" && Number.isFinite(next) && next >= min) onChange(next);
      }}
      className={`${FIELD} w-[64px]`}
    />
  );
}

/** Arrange in grid (wireframe 10c) with the preview on the canvas (FR-019, research R-12). */
function GridBody() {
  const popover = useEditor((s) => (s.popover?.kind === "grid" ? s.popover : null));
  const dryRun = useEditor((s) => s.dryRun);
  if (!popover) return null;
  const f = popover.fields;
  const single = popover.targets.length === 1;
  return (
    <>
      <div className="grid items-center gap-x-[6px] gap-y-[5px]" style={{ gridTemplateColumns: "56px minmax(0,1fr)" }}>
        <Row label="source">
          {(["selection", "copies"] as const).map((source) => (
            <button
              key={source}
              type="button"
              data-source={source}
              aria-pressed={f.source === source}
              disabled={source === "selection" ? single : !single}
              onClick={() => updateGrid({ source })}
              className={`h-[22px] rounded-sm px-2 text-[11.5px] ${
                f.source === source ? "bg-accent-900 text-accent-200" : "text-neutral-300 disabled:text-neutral-600"
              }`}
            >
              {source === "copies" ? "copies of…" : "selection"}
            </button>
          ))}
        </Row>
        <Row label="cols × rows">
          <NumberField label="Columns" value={f.cols} min={1} onChange={(cols) => updateGrid({ cols })} />
          <span className="text-neutral-500">×</span>
          <NumberField label="Rows" value={f.rows} min={1} onChange={(rows) => updateGrid({ rows })} />
        </Row>
        <Row label="gap">
          <NumberField label="Gap x" value={f.gapX} min={0} onChange={(gapX) => updateGrid({ gapX })} />
          <NumberField label="Gap y" value={f.gapY} min={0} onChange={(gapY) => updateGrid({ gapY })} />
        </Row>
        <Row label="cell">
          <select
            aria-label="Cell"
            value={f.cell ? "custom" : "largest"}
            onChange={(event) =>
              updateGrid({ cell: event.target.value === "custom" ? [200, 100] : null })
            }
            className={FIELD}
          >
            <option value="largest">largest child</option>
            <option value="custom">w × h</option>
          </select>
          {f.cell && (
            <>
              <NumberField label="Cell width" value={f.cell[0]} min={1} onChange={(w) => updateGrid({ cell: [w, f.cell![1]] })} />
              <NumberField label="Cell height" value={f.cell[1]} min={1} onChange={(h) => updateGrid({ cell: [f.cell![0], h] })} />
            </>
          )}
        </Row>
        <Row label="origin">
          <NumberField label="Origin x" value={f.origin[0]} min={-100000} onChange={(x) => updateGrid({ origin: [x, f.origin[1]] })} />
          <NumberField label="Origin y" value={f.origin[1]} min={-100000} onChange={(y) => updateGrid({ origin: [f.origin[0], y] })} />
        </Row>
        <Row label="order">
          <select
            aria-label="Order"
            value={`${f.order}/${f.by}`}
            onChange={(event) => {
              const [order, by] = event.target.value.split("/") as ["rows" | "columns", "position" | "id"];
              updateGrid({ order, by });
            }}
            className={FIELD}
          >
            <option value="rows/position">rows first · by position</option>
            <option value="rows/id">rows first · by ID</option>
            <option value="columns/position">columns first · by position</option>
            <option value="columns/id">columns first · by ID</option>
          </select>
        </Row>
        <Row label="group">
          <label className="flex items-center gap-1 text-neutral-300">
            <input
              type="checkbox"
              aria-label="Wrap in group"
              checked={f.group}
              onChange={(event) => updateGrid({ group: event.target.checked })}
            />
            wrap in “gridN”
          </label>
        </Row>
      </div>
      {dryRun && dryRun.extraRows > 0 && (
        <p data-testid="grid-extra-rows" className="m-0 text-[11px] text-accent-300">
          +{dryRun.extraRows} {dryRun.extraRows === 1 ? "row" : "rows"} for the extra elements
        </p>
      )}
      <p className="m-0 text-[10.5px] text-neutral-500">
        Writes absolute positions. To change the grid, undo and run it again.
      </p>
    </>
  );
}

/** Stagger births (wireframe 7b) with birth badges on the canvas (FR-020). */
function StaggerBody() {
  const popover = useEditor((s) => (s.popover?.kind === "stagger" ? s.popover : null));
  const segments = useEditor((s) => s.segments);
  if (!popover) return null;
  const f = popover.fields;
  return (
    <div className="grid items-center gap-x-[6px] gap-y-[5px]" style={{ gridTemplateColumns: "56px minmax(0,1fr)" }}>
      <Row label="from">
        <select
          aria-label="From segment"
          value={f.start}
          onChange={(event) => updateStagger({ start: Number(event.target.value) })}
          className={FIELD}
        >
          {segments.map((segment, index) => (
            <option key={segment.id} value={index + 1}>
              seg {index + 1}
              {segment.cue ? ` · ${segment.cue}` : ""}
            </option>
          ))}
        </select>
      </Row>
      <Row label="order">
        <select
          aria-label="Order"
          value={f.order}
          onChange={(event) => updateStagger({ order: event.target.value as "top" | "left" | "id" })}
          className={FIELD}
        >
          <option value="top">top → bottom</option>
          <option value="left">left → right</option>
          <option value="id">by ID</option>
        </select>
      </Row>
      <span />
      <label className="flex items-center gap-1 text-neutral-300">
        <input type="checkbox" aria-label="Add fade" checked={f.fade} onChange={(e) => updateStagger({ fade: e.target.checked })} />
        add fade
      </label>
      <span />
      <label className="flex items-center gap-1 text-neutral-300">
        <input type="checkbox" aria-label="Add cues if missing" checked={f.cues} onChange={(e) => updateStagger({ cues: e.target.checked })} />
        add cues if missing
      </label>
    </div>
  );
}

/** The open popover, fixed next to what opened it (design addendum "Popover placement"). */
export function Popovers() {
  const popover = useEditor((s) => s.popover);
  const error = useEditor((s) => s.dryRun?.error ?? null);
  useEffect(() => {
    if (!popover) return;
    const onKey = (event: KeyboardEvent) => {
      if (useEditor.getState().connection !== "open") return;
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        closePopover();
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [popover !== null]);
  if (!popover) return null;
  const title =
    popover.kind === "grid" ? "Arrange in grid" : `Stagger births · ${popover.targets.length} selected`;
  const left = Math.min(Math.max(16, popover.anchor.x), window.innerWidth - 276);
  const top = Math.min(Math.max(16, popover.anchor.y), window.innerHeight - 320);
  return (
    <section
      data-testid={popover.kind === "grid" ? "grid-popover" : "stagger-popover"}
      role="dialog"
      aria-label={title}
      className="fixed z-40 flex w-[260px] flex-col gap-2 rounded-[10px] bg-surface p-[10px] text-[12px] text-neutral-300"
      style={{ left, top, boxShadow: "var(--shadow-lg)" }}
    >
      <header className="flex items-center">
        <span className="flex-1 text-neutral-100">{title}</span>
        <button type="button" aria-label="Close" onClick={closePopover} className="text-neutral-400">
          <XIcon size={12} />
        </button>
      </header>
      {popover.kind === "grid" ? <GridBody /> : <StaggerBody />}
      {error && (
        <p role="alert" data-testid="popover-error" className="m-0 text-[11px]" style={{ color: DANGER }}>
          {error}
        </p>
      )}
      <footer className="flex justify-end gap-2">
        <button type="button" className="btn btn-ghost" style={BUTTON} onClick={closePopover}>
          Cancel
        </button>
        <button
          type="button"
          className="btn btn-primary"
          style={BUTTON}
          disabled={error !== null}
          onClick={applyPopover}
        >
          Apply
        </button>
      </footer>
    </section>
  );
}
