import { useEffect, useRef, useState } from "react";
import { onFrame, send } from "../connection/client";
import { useEditor } from "../connection/store";
import { fitSlide } from "./geometry";
import { SelectionOverlay } from "./SelectionOverlay";
import { usePointerGestures } from "./usePointerGestures";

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
  // Compared by value: every state message carries a new but equal array.
  const [resolutionW, resolutionH] = useEditor((s) => s.resolution);
  const setFocusArea = useEditor((s) => s.setFocusArea);
  const [slide, setSlide] = useState({ width: 1, height: 1 });
  const gestures = usePointerGestures();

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
        useEditor.setState({ geometry: frame.geometry });
      }
      const image = new ImageData(frame.pixels, frame.width, frame.height);
      canvas.getContext("2d", { alpha: false })!.putImageData(image, frame.x, frame.y);
    });
  }, []);

  return (
    <div
      ref={areaRef}
      data-docs-region="canvas"
      className="relative flex h-full min-h-0 min-w-0 items-center justify-center overflow-hidden"
      style={{
        background:
          "radial-gradient(circle at 50% 40%, var(--color-neutral-900), var(--color-bg) 70%)",
      }}
    >
      <CanvasHint />
      <div
        className="relative"
        data-testid="slide"
        style={{ width: slide.width, height: slide.height, boxShadow: "var(--shadow-md)" }}
        onPointerDownCapture={() => setFocusArea("canvas")}
        {...gestures}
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
