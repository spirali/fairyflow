import { PlusIcon } from "@phosphor-icons/react";
import { type PointerEvent, useRef, memo } from "react";
import { send } from "../connection/client";
import type { OverlayLayout } from "../connection/generated/OverlayLayout";
import { newRequest } from "../properties/usePanelEdit";

/** Where a slide point sits in the overlay, as CSS percentages. */
function at(x: number, y: number, width: number, height: number) {
  return { left: `${(x / width) * 100}%`, top: `${(y / height) * 100}%` };
}

/**
 * The selected row's or column's outline, gap bars and reserved slots (wireframe 10a), drawn
 * from the server's geometry. Dragging a gap bar changes the gap through a panel gesture
 * (research R-10).
 */
function LayoutShapesView({ layout, px }: { layout: OverlayLayout; px: number }) {
  const drag = useRef<{ start: number; gap: number; pointer: number } | null>(null);
  const row = layout.direction === "row";

  const onDown = (event: PointerEvent<SVGRectElement>) => {
    event.stopPropagation();
    event.preventDefault();
    event.currentTarget.setPointerCapture(event.pointerId);
    drag.current = {
      start: row ? event.clientX : event.clientY,
      gap: layout.gap,
      pointer: event.pointerId,
    };
    send({ type: "panel_gesture_begin", targets: [layout.id], target: { type: "selection" }, member: "gap" });
  };
  const onMove = (event: PointerEvent<SVGRectElement>) => {
    const current = drag.current;
    if (!current) return;
    // Screen pixels to slide units; one shared gap, so the dragged bar follows the pointer.
    const moved = ((row ? event.clientX : event.clientY) - current.start) * px;
    send({ type: "panel_gesture_update", value: Math.max(0, Math.round(current.gap + moved)) });
  };
  const onUp = (event: PointerEvent<SVGRectElement>) => {
    if (!drag.current) return;
    event.stopPropagation();
    drag.current = null;
    send({ type: "panel_gesture_end", request: newRequest() });
  };
  const onCancel = () => {
    if (!drag.current) return;
    drag.current = null;
    send({ type: "panel_gesture_cancel" });
  };

  const { outline } = layout;
  return (
    <g data-testid="layout-overlay" data-layout={layout.id}>
      <rect
        data-layout-outline
        x={outline.x}
        y={outline.y}
        width={outline.w}
        height={outline.h}
        fill="none"
        stroke="var(--color-accent-500)"
        strokeWidth={1.5}
        strokeDasharray="6 4"
        vectorEffect="non-scaling-stroke"
      />
      {layout.reserved.map((slot) => (
        <rect
          key={slot.bounds.id}
          data-reserved={slot.bounds.id}
          x={slot.bounds.x}
          y={slot.bounds.y}
          width={slot.bounds.w}
          height={slot.bounds.h}
          fill="none"
          stroke="var(--color-neutral-500)"
          strokeWidth={1}
          strokeDasharray="4 3"
          vectorEffect="non-scaling-stroke"
        />
      ))}
      {layout.gaps.map((bar, i) => {
        // A bar stays easy to grab even when the gap is small.
        const grab = 8 * px;
        const x = row ? bar.x + bar.w / 2 - Math.max(bar.w, grab) / 2 : bar.x;
        const y = row ? bar.y : bar.y + bar.h / 2 - Math.max(bar.h, grab) / 2;
        return (
          <rect
            key={i}
            data-gap={i}
            x={x}
            y={y}
            width={row ? Math.max(bar.w, grab) : bar.w}
            height={row ? bar.h : Math.max(bar.h, grab)}
            fill="color-mix(in srgb, var(--color-accent-500) 22%, transparent)"
            style={{ pointerEvents: "all", cursor: row ? "ew-resize" : "ns-resize" }}
            onPointerDown={onDown}
            onPointerMove={onMove}
            onPointerUp={onUp}
            onPointerCancel={onCancel}
            onLostPointerCapture={onCancel}
          />
        );
      })}
      {layout.insertion && (
        <line
          data-testid="insertion-line"
          x1={layout.insertion[0][0]}
          y1={layout.insertion[0][1]}
          x2={layout.insertion[1][0]}
          y2={layout.insertion[1][1]}
          stroke="var(--color-accent)"
          strokeWidth={2}
          vectorEffect="non-scaling-stroke"
        />
      )}
    </g>
  );
}

/** The label, slot labels and "+ item" button, as HTML over the slide. */
function LayoutLabelsView({
  layout,
  width,
  height,
}: {
  layout: OverlayLayout;
  width: number;
  height: number;
}) {
  const addItem = () => {
    send({ type: "layout_action", request: newRequest(), action: { type: "add_item", group: layout.id } });
  };
  return (
    <>
      <div
        data-testid="layout-label"
        className="pointer-events-none absolute -translate-y-full whitespace-nowrap rounded-[4px] bg-accent-900 px-[6px] py-px font-mono text-[10.5px] text-accent-200"
        style={at(layout.outline.x, layout.outline.y - 4, width, height)}
      >
        {layout.label}
      </div>
      {layout.reserved.map((slot) => (
        <div
          key={slot.bounds.id}
          data-reserved-label={slot.bounds.id}
          className="pointer-events-none absolute rounded-[3px] border border-dashed border-neutral-600 px-1 text-[10px] text-neutral-400"
          style={at(slot.bounds.x + 4, slot.bounds.y + 4, width, height)}
        >
          {slot.label}
        </div>
      ))}
      {layout.add_item && (
        <button
          type="button"
          data-testid="add-item"
          onPointerDown={(event) => event.stopPropagation()}
          onClick={addItem}
          className="absolute flex h-[20px] items-center gap-1 rounded-[4px] border border-accent-700 bg-surface px-[6px] text-[11px] text-accent-200 hover:bg-accent-900"
          style={at(layout.add_item[0], layout.add_item[1], width, height)}
        >
          <PlusIcon size={10} />
          item
        </button>
      )}
    </>
  );
}

/** Drawn again only when its props change: the overlay is resent with every frame. */
export const LayoutShapes = memo(LayoutShapesView);

/** Drawn again only when its props change: the overlay is resent with every frame. */
export const LayoutLabels = memo(LayoutLabelsView);
