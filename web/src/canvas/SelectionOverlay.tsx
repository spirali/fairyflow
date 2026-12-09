import { useLayoutEffect, useRef, useState } from "react";
import type { Overlay } from "../connection/generated/Overlay";
import { useEditor } from "../connection/store";
import { GroupMenu } from "../app/GroupMenu";
import { BindingShapes } from "./BindingOverlay";
import { CameraFrameLabel, CameraFrameShapes } from "./CameraFrameOverlay";
import { LayoutLabels, LayoutShapes } from "./LayoutOverlay";
import { RESIZE_HANDLES } from "./geometry";
import { PlaceholderOverlay } from "./PlaceholderOverlay";
import { BirthBadges, GridPreview } from "./PopoverOverlay";

/** Slide units per CSS pixel of the overlay, so handles keep their screen size. */
function useUnitsPerPixel(width: number) {
  const ref = useRef<SVGSVGElement>(null);
  const [scale, setScale] = useState(1);
  useLayoutEffect(() => {
    const svg = ref.current;
    if (!svg) return;
    const update = () => setScale(svg.clientWidth > 0 ? width / svg.clientWidth : 1);
    update();
    const observer = new ResizeObserver(update);
    observer.observe(svg);
    return () => observer.disconnect();
  }, [width]);
  return { ref, scale };
}

/** Unselected nodes as one path: 8px squares for corners, 8px circles for smooth nodes. */
function unselectedNodes(overlay: Overlay, px: number): string {
  const r = 4 * px;
  const parts: string[] = [];
  for (const node of overlay.nodes) {
    if (node.selected) continue;
    const { x, y } = node;
    parts.push(
      node.smooth
        ? `M${x - r} ${y}a${r} ${r} 0 1 0 ${2 * r} 0a${r} ${r} 0 1 0 ${-2 * r} 0Z`
        : `M${x - r} ${y - r}h${2 * r}v${2 * r}h${-2 * r}Z`,
    );
  }
  return parts.join("");
}

/** Nodes of the shape in node editing or being drawn, with handles of selected nodes (addendum). */
function NodeOverlay({ overlay, px }: { overlay: Overlay; px: number }) {
  return (
    <g
      data-testid="node-overlay"
      data-mode={overlay.mode}
      data-node-count={overlay.nodes.length}
    >
      {overlay.marquee && (
        <rect
          data-marquee
          x={overlay.marquee.x}
          y={overlay.marquee.y}
          width={overlay.marquee.w}
          height={overlay.marquee.h}
          fill="color-mix(in srgb, var(--color-accent-900) 30%, transparent)"
          stroke="var(--color-accent-500)"
          strokeWidth={1}
          strokeDasharray="4 3"
          vectorEffect="non-scaling-stroke"
        />
      )}
      {overlay.nodes.map((node, i) =>
        [node.in, node.out].map(
          (end, j) =>
            end && (
              <g key={`handle-${i}-${j}`} data-handle-of={i}>
                <line
                  x1={node.x}
                  y1={node.y}
                  x2={end[0]}
                  y2={end[1]}
                  stroke="var(--color-accent-400)"
                  strokeWidth={1}
                  vectorEffect="non-scaling-stroke"
                />
                <circle cx={end[0]} cy={end[1]} r={3 * px} fill="var(--color-accent-200)" />
              </g>
            ),
        ),
      )}
      {/* The node tool's hovered segment, 1px thicker in accent-300 (feature 012 addendum). */}
      {overlay.hover?.segment && (
        <path
          data-testid="hover-segment"
          d={`M${overlay.hover.segment[0][0]} ${overlay.hover.segment[0][1]}C${overlay.hover.segment[1][0]} ${overlay.hover.segment[1][1]} ${overlay.hover.segment[2][0]} ${overlay.hover.segment[2][1]} ${overlay.hover.segment[3][0]} ${overlay.hover.segment[3][1]}`}
          fill="none"
          stroke="var(--color-accent-300)"
          strokeWidth={3}
          vectorEffect="non-scaling-stroke"
        />
      )}
      {/* A pinned path's ends: a 2px accent ring, and the relation badge when attached. */}
      {overlay.nodes.map((node, i) =>
        node.pinned ? (
          <g key={`pinned-${i}`} data-pinned-end={i} data-attached={node.attached ? "" : undefined}>
            <circle
              cx={node.x}
              cy={node.y}
              r={7 * px}
              fill="none"
              stroke="var(--color-accent)"
              strokeWidth={2}
              vectorEffect="non-scaling-stroke"
            />
            {node.attached && (
              <text
                x={node.x + 9 * px}
                y={node.y - 7 * px}
                fill="var(--color-accent-300)"
                fontSize={8 * px}
                fontFamily="JetBrains Mono, monospace"
              >
                ƒ
              </text>
            )}
          </g>
        ) : null,
      )}
      {/* Unselected nodes in two paths, so a 500-node path stays cheap to redraw. */}
      <path
        d={unselectedNodes(overlay, px)}
        fill="var(--color-bg)"
        stroke="var(--color-accent)"
        strokeWidth={1.5}
        vectorEffect="non-scaling-stroke"
      />
      {overlay.nodes.map((node, i) => {
        if (!node.selected) return null;
        const common = {
          fill: "var(--color-accent)",
          stroke: "var(--color-accent)",
          strokeWidth: 1.5,
          vectorEffect: "non-scaling-stroke" as const,
          "data-node": i,
          "data-selected": "",
        };
        // Smooth nodes are 8px circles, corners 8px squares.
        return node.smooth ? (
          <circle key={`node-${i}`} cx={node.x} cy={node.y} r={4 * px} {...common} />
        ) : (
          <rect
            key={`node-${i}`}
            x={node.x - 4 * px}
            y={node.y - 4 * px}
            width={8 * px}
            height={8 * px}
            {...common}
          />
        );
      })}
    </g>
  );
}

/** A selected arrow's handles and targets, and anchor dots while Ctrl-dragging. */
function ArrowOverlay({ overlay, px }: { overlay: Overlay; px: number }) {
  const arrow = overlay.arrow;
  return (
    <g data-testid="arrow-overlay">
      {arrow?.targets.map((t, i) => (
        <rect
          key={`target-${i}`}
          data-target={t.id}
          x={t.x}
          y={t.y}
          width={t.w}
          height={t.h}
          fill="none"
          stroke="var(--color-accent-500)"
          strokeWidth={1}
          strokeDasharray="4 3"
          vectorEffect="non-scaling-stroke"
        />
      ))}
      {arrow && (
        <>
          {/* Start: a 10px ring with a 2px accent border on the background. */}
          <circle
            data-handle="start"
            cx={arrow.start[0]}
            cy={arrow.start[1]}
            r={4 * px}
            fill="var(--color-bg)"
            stroke="var(--color-accent)"
            strokeWidth={2}
            vectorEffect="non-scaling-stroke"
          />
          {/* The middle of a simple body bends it, drawn as the addendum's ghost node. */}
          {arrow.mid && (
            <circle
              data-handle="mid"
              cx={arrow.mid[0]}
              cy={arrow.mid[1]}
              r={3 * px}
              fill="var(--color-bg)"
              stroke="var(--color-accent-400)"
              strokeWidth={1.5}
              vectorEffect="non-scaling-stroke"
            />
          )}
          {/* End: a 10px solid accent dot with a 5px glow at 25%. */}
          <circle
            data-handle="end"
            cx={arrow.end[0]}
            cy={arrow.end[1]}
            r={5 * px}
            fill="var(--color-accent)"
            style={{
              filter:
                "drop-shadow(0 0 5px color-mix(in srgb, var(--color-accent) 25%, transparent))",
            }}
          />
        </>
      )}
      {overlay.anchors.map((a, i) =>
        a.hot ? (
          <circle
            key={`anchor-${i}`}
            data-anchor="hot"
            cx={a.x}
            cy={a.y}
            r={5 * px}
            fill="var(--color-accent)"
            style={{
              filter:
                "drop-shadow(0 0 5px color-mix(in srgb, var(--color-accent) 25%, transparent))",
            }}
          />
        ) : (
          <circle
            key={`anchor-${i}`}
            data-anchor=""
            cx={a.x}
            cy={a.y}
            r={3 * px}
            fill="var(--color-accent-500)"
          />
        ),
      )}
    </g>
  );
}

/**
 * The eight resize handles of the one selected element: 8 px squares at the points the server
 * sent. The server also hit-tests them, so the squares take no pointer events.
 */
function ResizeHandles({ overlay, px }: { overlay: Overlay; px: number }) {
  if (!overlay.resize) return null;
  const half = 4 * px;
  return (
    <g data-testid="resize-handles" data-element={overlay.resize.id}>
      {overlay.resize.handles.map(([x, y], i) => (
        <rect
          key={RESIZE_HANDLES[i]}
          data-testid={`resize-handle-${RESIZE_HANDLES[i]}`}
          x={x - half}
          y={y - half}
          width={2 * half}
          height={2 * half}
          fill="var(--color-accent-200)"
          stroke="var(--color-bg)"
          strokeWidth={1.5}
          vectorEffect="non-scaling-stroke"
        />
      ))}
    </g>
  );
}

/** Selection outlines and handles, drawn only from the geometry of the frame on screen. */
export function SelectionOverlay() {
  const geometry = useEditor((s) => s.geometry);
  const previewBounds = useEditor((s) => s.previewBounds);
  const [width, height] = useEditor((s) => s.resolution);
  const messageBounds = useEditor(
    (s) => s.programQuestion?.bounds ?? s.elementMessage?.bounds ?? null,
  );
  const { ref, scale } = useUnitsPerPixel(width);
  const overlay = geometry?.overlay ?? null;
  const nodeEdit = useEditor((s) => s.nodeEdit);
  const tool = useEditor((s) => s.tool);
  return (
    <>
      <svg
        ref={ref}
        className="pointer-events-none absolute inset-0 h-full w-full"
        viewBox={`0 0 ${width} ${height}`}
        data-testid="selection-overlay"
      >
        {geometry?.bounds.map((b) => {
          const box = { x: b.x, y: b.y, width: b.w, height: b.h, fill: "none" };
          return (
            // The dark edge keeps the outline visible on any slide content.
            <g key={b.id}>
              <rect
                {...box}
                stroke="var(--color-bg)"
                strokeWidth={3.5}
                vectorEffect="non-scaling-stroke"
              />
              {/* In node editing the outline turns dashed (addendum). */}
              <rect
                {...box}
                data-element={b.id}
                stroke={b.id === nodeEdit ? "var(--color-accent-700)" : "var(--color-accent-200)"}
                strokeWidth={1.5}
                strokeDasharray={b.id === nodeEdit ? "4 3" : undefined}
                vectorEffect="non-scaling-stroke"
              />
            </g>
          );
        })}
        {geometry?.visible.map((b) => (
          // The part of a clipped element that shows: a fainter outline inside the full one.
          <rect
            key={b.id}
            data-testid="visible-outline"
            data-element={b.id}
            x={b.x}
            y={b.y}
            width={b.w}
            height={b.h}
            fill="none"
            stroke="var(--color-accent-200)"
            strokeOpacity={0.5}
            strokeWidth={1}
            vectorEffect="non-scaling-stroke"
          />
        ))}
        {overlay?.text_cursor && (
          // The caret of a new text or code element before its first character (addendum).
          <rect
            data-testid="text-caret"
            x={overlay.text_cursor[0]}
            y={overlay.text_cursor[1]}
            width={2 * scale}
            height={overlay.text_cursor[2]}
            fill="var(--color-accent-300)"
          >
            <animate
              attributeName="opacity"
              values="1;1;0;0"
              keyTimes="0;0.5;0.5;1"
              dur="1s"
              repeatCount="indefinite"
            />
          </rect>
        )}
        {overlay?.layout && <LayoutShapes layout={overlay.layout} px={scale} />}
        {overlay?.grid && <GridPreview overlay={overlay} px={scale} />}
        {overlay?.ghost && (
          // A row's or column's child being dragged (research R-11).
          <rect
            data-testid="drag-ghost"
            x={overlay.ghost.x}
            y={overlay.ghost.y}
            width={overlay.ghost.w}
            height={overlay.ghost.h}
            fill="none"
            stroke="var(--color-accent)"
            strokeWidth={1}
            strokeDasharray="4 3"
            vectorEffect="non-scaling-stroke"
          />
        )}
        {overlay && overlay.relations.length > 0 && <BindingShapes overlay={overlay} px={scale} />}
        {overlay && <ArrowOverlay overlay={overlay} px={scale} />}
        {geometry?.cameraFrame && (
          <CameraFrameShapes frame={geometry.cameraFrame} width={width} height={height} px={scale} />
        )}
        {overlay && tool === "select" && <ResizeHandles overlay={overlay} px={scale} />}
        {overlay && (overlay.nodes.length > 0 || overlay.marquee) && (
          <NodeOverlay overlay={overlay} px={scale} />
        )}
        {messageBounds && (
          <rect
            data-message-anchor
            x={messageBounds.x}
            y={messageBounds.y}
            width={messageBounds.w}
            height={messageBounds.h}
            fill="none"
          />
        )}
        {previewBounds.map((b) => (
          <rect
            key={b.id}
            data-preview={b.id}
            x={b.x}
            y={b.y}
            width={b.w}
            height={b.h}
            fill="none"
            stroke="var(--color-accent-400)"
            strokeWidth={2}
            vectorEffect="non-scaling-stroke"
            style={{
              filter:
                "drop-shadow(0 0 6px color-mix(in srgb, var(--color-accent-400) 35%, transparent))",
            }}
          />
        ))}
      </svg>
      {geometry?.cameraFrame && (
        <CameraFrameLabel frame={geometry.cameraFrame} width={width} height={height} />
      )}
      {overlay?.layout && <LayoutLabels layout={overlay.layout} width={width} height={height} />}
      {overlay && overlay.placeholders.length > 0 && (
        <PlaceholderOverlay overlay={overlay} width={width} height={height} />
      )}
      <GroupMenu width={width} height={height} />
      <BirthBadges width={width} height={height} />
      {overlay?.arrow?.labels.map((label) => (
        // The relation label sits beside the attached end (accepted mock).
        <div
          key={label.end}
          data-relation-label={label.end}
          className="pointer-events-none absolute whitespace-nowrap rounded-[5px] border border-accent-700 bg-surface px-[6px] py-px font-mono text-[10.5px] text-accent-200"
          style={{
            left: `calc(${(label.x / width) * 100}% + 10px)`,
            top: `calc(${(label.y / height) * 100}% - 22px)`,
          }}
        >
          {label.text}
        </div>
      ))}
    </>
  );
}
