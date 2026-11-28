import { type DragEvent, type PointerEvent, useEffect, useRef, useState } from "react";
import { importFile, onFrame, send } from "../connection/client";
import { useEditor } from "../connection/store";
import { keepShared } from "../connection/mergeState";
import { drawFramePart } from "./frameDecoder";
import { fitSlide, handleAt, resizeCursor, toSlide } from "./geometry";
import { SelectionOverlay } from "./SelectionOverlay";
import { usePointerGestures } from "./usePointerGestures";

function hasFiles(event: DragEvent): boolean {
  return Array.from(event.dataTransfer?.types ?? []).includes("Files");
}

/**
 * Copies files dropped on the canvas into `assets/` and places the readable ones side by
 * side from the drop point, with any tool active (FR-006a, research R-07).
 */
export async function dropImages(files: File[], at: { x: number; y: number }): Promise<void> {
  const results = await Promise.all(files.map((file) => importFile(file)));
  const paths: string[] = [];
  for (const result of results) {
    if (result.path) paths.push(result.path);
    else if (result.error) {
      useEditor.getState().addToast({ level: "warning", text: result.error, action: null });
    }
  }
  if (paths.length > 0) send({ type: "place_images", paths, x: at.x, y: at.y });
}

/** The keys of the pen and of node editing, in the canvas's top-right info line. */
function CanvasHint() {
  const tool = useEditor((s) => s.tool);
  const nodeEdit = useEditor((s) => s.nodeEdit);
  const text =
    tool === "pen"
      ? "pen · click corner · drag smooth · Enter finish"
      : nodeEdit
        ? "nodes · Del delete · S smooth/corner · Esc done"
        : null;
  if (!text) return null;
  return (
    <div
      data-testid="canvas-hint"
      className="pointer-events-none absolute right-3 top-2 font-mono text-[11px] text-neutral-500"
    >
      {text}
    </div>
  );
}

/** Shows frames rendered by the server. Holds no scene data of its own. */
export function FrameView() {
  const areaRef = useRef<HTMLDivElement>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  // The client keeps the same array while the resolution doesn't change (mergeState.ts).
  const [resolutionW, resolutionH] = useEditor((s) => s.resolution);
  const setFocusArea = useEditor((s) => s.setFocusArea);
  const [slide, setSlide] = useState({ width: 1, height: 1 });
  const [dropping, setDropping] = useState(false);
  const slideRef = useRef<HTMLDivElement>(null);
  const gestures = usePointerGestures();
  // The cursor over a resize handle (feature 022); the server decides what a press grabs.
  const [resizing, setResizing] = useState<string | undefined>();
  const onPointerMove = (event: PointerEvent<HTMLDivElement>) => {
    gestures.onPointerMove(event);
    const { tool, resolution } = useEditor.getState();
    const handles = useEditor.getState().geometry?.overlay?.resize?.handles;
    // With Alt, a press moves the selection even on a handle.
    if (tool !== "select" || !handles || event.buttons !== 0 || event.altKey) {
      setResizing(undefined);
      return;
    }
    const box = event.currentTarget.getBoundingClientRect();
    const point = toSlide(event.clientX - box.left, event.clientY - box.top, box.width, resolution);
    // The server's reach, 7 screen pixels, in slide units.
    const found = handleAt(handles, point, (7 * resolution[0]) / box.width);
    setResizing(found === null ? undefined : resizeCursor(handles, found));
  };
  // The node tool's cursor: `move` over a node, `grab` over a segment (design addendum).
  const hover = useEditor((s) => s.geometry?.overlay?.hover ?? null);
  const picking = useEditor((s) => s.pick !== null);
  const ctrlPick = useEditor((s) => s.ctrlPick);
  const cursor = picking || ctrlPick ? "crosshair" : hover ? (hover.node ? "move" : "grab") : resizing;
  // Escape leaves picking without choosing anything.
  useEffect(() => {
    if (!picking) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      useEditor.setState({ pick: null });
      send({ type: "pick_mode", on: false });
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [picking]);

  const onDragOver = (event: DragEvent) => {
    if (!hasFiles(event)) return;
    event.preventDefault();
    if (event.dataTransfer) event.dataTransfer.dropEffect = "copy";
    setDropping(true);
  };
  const onDrop = (event: DragEvent) => {
    if (!hasFiles(event)) return;
    event.preventDefault();
    setDropping(false);
    const box = slideRef.current!.getBoundingClientRect();
    const at = toSlide(
      event.clientX - box.left,
      event.clientY - box.top,
      box.width,
      useEditor.getState().resolution,
    );
    void dropImages(Array.from(event.dataTransfer.files), at);
  };

  useEffect(() => {
    const area = areaRef.current!;
    const update = () => {
      const next = fitSlide(area.clientWidth, area.clientHeight, [resolutionW, resolutionH]);
      // An unchanged size must not ask the server for a new full frame.
      setSlide((current) =>
        current.width === next.width && current.height === next.height ? current : next,
      );
    };
    const observer = new ResizeObserver(update);
    observer.observe(area);
    update();
    return () => observer.disconnect();
  }, [resolutionW, resolutionH]);

  useEffect(() => {
    if (slide.width > 1) {
      send({
        type: "viewport",
        width: slide.width,
        height: slide.height,
        dpr: window.devicePixelRatio || 1,
      });
    }
  }, [slide]);

  // A new connection needs the size again.
  const scenesLoaded = useEditor((s) => s.scenes.length > 0);
  useEffect(() => {
    if (scenesLoaded && slide.width > 1) {
      send({
        type: "viewport",
        width: slide.width,
        height: slide.height,
        dpr: window.devicePixelRatio || 1,
      });
    }
    // Only when the first state arrives.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [scenesLoaded]);

  useEffect(() => {
    onFrame((frame) => {
      const canvas = canvasRef.current;
      if (!canvas) return;
      if (frame.geometry) {
        if (
          canvas.width !== frame.geometry.frameWidth ||
          canvas.height !== frame.geometry.frameHeight
        ) {
          canvas.width = frame.geometry.frameWidth;
          canvas.height = frame.geometry.frameHeight;
        }
        // Every frame brings the whole overlay: unchanged parts keep their objects.
        useEditor.setState({ geometry: keepShared(useEditor.getState().geometry, frame.geometry) });
      }
      drawFramePart(canvas, frame);
    });
  }, []);

  return (
    <div
      ref={areaRef}
      data-docs-region="canvas"
      data-dropping={dropping || undefined}
      className="relative flex h-full min-h-0 min-w-0 items-center justify-center overflow-hidden"
      style={{
        background:
          "radial-gradient(circle at 50% 40%, var(--color-neutral-900), var(--color-bg) 70%)",
      }}
      onDragEnter={onDragOver}
      onDragOver={onDragOver}
      onDragLeave={(event) => {
        if (!event.currentTarget.contains(event.relatedTarget as Node | null)) setDropping(false);
      }}
      onDrop={onDrop}
    >
      <CanvasHint />
      {dropping && (
        // Drop feedback (design addendum "Drops on the canvas").
        <div
          data-testid="drop-feedback"
          className="pointer-events-none absolute inset-[6px] z-10 grid place-items-center rounded-[6px] border-2 border-dashed border-accent-400"
        >
          <span className="rounded-full bg-accent-900 px-3 py-1 text-[12px] text-accent-100">
            Drop to copy into assets/
          </span>
        </div>
      )}
      {picking && (
        <div
          data-testid="pick-banner"
          className="pointer-events-none absolute left-1/2 top-[10px] z-10 -translate-x-1/2 rounded-full bg-accent-900 px-3 py-1 text-[12px] text-accent-100 shadow-md"
        >
          Click an element to pick it · Esc to cancel
        </div>
      )}
      <div
        ref={slideRef}
        className={picking ? "relative outline outline-2 outline-accent-400" : "relative"}
        data-testid="slide"
        style={{
          width: slide.width,
          height: slide.height,
          boxShadow: "var(--shadow-md)",
          cursor,
        }}
        // Picking a reference leaves the focus where it was, on the element being bound.
        onPointerDownCapture={() => {
          if (!useEditor.getState().pick) setFocusArea("canvas");
        }}
        {...gestures}
        onPointerMove={onPointerMove}
      >
        <canvas
          ref={canvasRef}
          data-testid="slide-canvas"
          className="block h-full w-full rounded-[2px]"
        />
        <SelectionOverlay />
      </div>
    </div>
  );
}
