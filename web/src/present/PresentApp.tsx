import { useEffect, useRef, useState } from "react";
import { fitSlide } from "../canvas/geometry";
import type { PresentServerMessage } from "../connection/generated/PresentServerMessage";
import { connectPresent } from "./presentClient";

/** How long the mouse pointer stays visible without moving. */
const POINTER_IDLE_MS = 2000;

/** Set while the page unloads (reload, or Present loading it afresh), when nothing may close it. */
let unloading = false;
// Firefox closes the page's sockets as soon as a navigation starts, before `pagehide`, so the
// flag is set on `beforeunload`, the first event of a navigation, and again on `pagehide`.
for (const event of ["beforeunload", "pagehide"]) {
  window.addEventListener(event, () => {
    unloading = true;
  });
}

function closeWindow() {
  // Firefox runs the socket's close handler while the page unloads; closing the window then would
  // turn a reload into closing it.
  if (!unloading) window.close();
}

/** "Present from here": only the slide, fitted on black, driven by Next and Back keys. */
export function PresentApp({ secret }: { secret: string }) {
  const area = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const [resolution, setResolution] = useState<[number, number]>([1920, 1080]);
  const [slide, setSlide] = useState({ width: 1, height: 1 });
  const [pointerIdle, setPointerIdle] = useState(false);
  const connection = useRef<ReturnType<typeof connectPresent> | null>(null);

  useEffect(() => {
    const onMessage = (message: PresentServerMessage) => {
      if (message.type === "present_state") {
        setResolution([message.resolution[0], message.resolution[1]]);
        const project = message.project_name ? `${message.project_name} · ` : "";
        document.title = `${project}${message.scene} · seg ${message.segment}/${message.segments} — FairyFlow Present`;
      } else if (message.type === "session_replaced") {
        closeWindow();
      }
    };
    connection.current = connectPresent(secret, {
      canvas: () => canvas.current,
      onMessage,
      onClosed: closeWindow,
    });
    // The editor window that opened this one has closed.
    const watch = window.setInterval(() => {
      if (window.opener === null || window.opener?.closed) closeWindow();
    }, 1000);
    return () => {
      window.clearInterval(watch);
      connection.current?.close();
      connection.current = null;
    };
  }, [secret]);

  // Fit the slide, and tell the server the size it is drawn at.
  useEffect(() => {
    const element = area.current!;
    const update = () => {
      const next = fitSlide(element.clientWidth, element.clientHeight, resolution, 0);
      setSlide((current) => (current.width === next.width && current.height === next.height ? current : next));
    };
    const observer = new ResizeObserver(update);
    observer.observe(element);
    update();
    return () => observer.disconnect();
  }, [resolution]);

  useEffect(() => {
    if (slide.width <= 1) return;
    const sendSize = () =>
      connection.current?.send({ type: "viewport", width: slide.width, height: slide.height, dpr: window.devicePixelRatio || 1 });
    sendSize();
    // The socket may still be opening on the first size.
    const retry = window.setTimeout(sendSize, 300);
    return () => window.clearTimeout(retry);
  }, [slide]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const send = connection.current?.send;
      if (!send) return;
      switch (event.key) {
        case "ArrowRight":
        case "PageDown":
        case " ":
        case "Enter":
          if (!event.repeat) send({ type: "next" });
          break;
        case "ArrowLeft":
        case "PageUp":
          if (!event.repeat) send({ type: "back" });
          break;
        case "Home":
          send({ type: "home" });
          break;
        case "End":
          send({ type: "end" });
          break;
        case "f":
        case "F":
        case "F5":
        case "F11":
          // F5 toggles full screen, as in the native player, and never reloads.
          if (document.fullscreenElement) void document.exitFullscreen();
          else void document.documentElement.requestFullscreen().catch(() => {});
          break;
        case "Escape":
          // The browser leaves full screen by itself; outside it, Escape closes the window.
          if (!document.fullscreenElement) closeWindow();
          break;
        default:
          return;
      }
      event.preventDefault();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  useEffect(() => {
    let timer = window.setTimeout(() => setPointerIdle(true), POINTER_IDLE_MS);
    const onMove = () => {
      setPointerIdle(false);
      window.clearTimeout(timer);
      timer = window.setTimeout(() => setPointerIdle(true), POINTER_IDLE_MS);
    };
    window.addEventListener("pointermove", onMove);
    return () => {
      window.removeEventListener("pointermove", onMove);
      window.clearTimeout(timer);
    };
  }, []);

  return (
    <div
      ref={area}
      data-testid="present"
      className="fixed inset-0 flex items-center justify-center overflow-hidden"
      style={{ background: "#000", cursor: pointerIdle ? "none" : undefined }}
    >
      <canvas
        ref={canvas}
        data-testid="present-canvas"
        style={{ width: slide.width, height: slide.height, display: "block" }}
      />
    </div>
  );
}

/** Shown instead of a blank page when the window has no connection key. */
export function PresentNoKey() {
  return (
    <div
      data-testid="present-no-key"
      className="fixed inset-0 flex items-center justify-center"
      style={{ background: "#000", color: "var(--color-neutral-400)", font: "12.5px Inter, sans-serif" }}
    >
      Not connected to the editor. Press Present in the editor to show the slides here.
    </div>
  );
}
