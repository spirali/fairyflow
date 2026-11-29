import { drawFramePart, parseFrame } from "../canvas/frameDecoder";
import type { PresentClientMessage } from "../connection/generated/PresentClientMessage";
import type { PresentServerMessage } from "../connection/generated/PresentServerMessage";

export interface PresentHandlers {
  canvas: () => HTMLCanvasElement | null;
  onMessage: (message: PresentServerMessage) => void;
  onClosed: () => void;
}

/** The present window's socket: it sends only navigation, size and acknowledgements. */
export function connectPresent(secret: string, handlers: PresentHandlers) {
  const socket = new WebSocket(`ws://${location.host}/ws?secret=${secret}&role=present`);
  socket.binaryType = "arraybuffer";
  let opened = false;
  let closing = false;
  // The size is asked for before the socket opens: the latest one is sent when it does.
  let viewport: PresentClientMessage | null = null;
  const send = (message: PresentClientMessage) => {
    if (message.type === "viewport") viewport = message;
    if (socket.readyState === WebSocket.OPEN) socket.send(JSON.stringify(message));
  };
  socket.onopen = () => {
    opened = true;
    if (viewport) send(viewport);
  };
  socket.onmessage = (event) => {
    if (closing) return;
    if (typeof event.data === "string") {
      const message = JSON.parse(event.data) as PresentServerMessage;
      if (message.type === "frame_size") {
        const canvas = handlers.canvas();
        if (canvas && (canvas.width !== message.width || canvas.height !== message.height)) {
          canvas.width = message.width;
          canvas.height = message.height;
        }
      }
      handlers.onMessage(message);
      return;
    }
    const part = parseFrame(event.data as ArrayBuffer);
    const canvas = handlers.canvas();
    if (canvas) drawFramePart(canvas, part);
    if (part.remaining === 0) send({ type: "frame_ack", seq: part.seq });
  };
  socket.onclose = () => {
    // The editor stopped (or another present window took over).
    if (opened && !closing) handlers.onClosed();
  };
  const close = () => {
    closing = true;
    socket.close();
  };
  return { send, close, isOpen: () => socket.readyState === WebSocket.OPEN };
}
