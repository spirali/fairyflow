import type { ClientMessage } from "./generated/ClientMessage";
import type { ServerMessage } from "./generated/ServerMessage";
import { type FrameGeometry, useEditor } from "./store";

const SECRET_KEY = "ff2-secret";

/** Reads the secret from the URL fragment, then removes it from the address bar. */
export function takeSecret(): string | null {
  const match = location.hash.match(/secret=([0-9a-f]+)/);
  if (match) {
    history.replaceState(null, "", location.pathname + location.search);
    try {
      sessionStorage.setItem(SECRET_KEY, match[1]);
    } catch {
      // Without storage a reload needs the launch URL again.
    }
    return match[1];
  }
  try {
    return sessionStorage.getItem(SECRET_KEY);
  } catch {
    return null;
  }
}

export interface Frame {
  x: number;
  y: number;
  width: number;
  height: number;
  pixels: Uint8ClampedArray<ArrayBuffer>;
  geometry: FrameGeometry | null;
  seq: number;
}

const HEADER_BYTES = 20;

export function parseFrame(buffer: ArrayBuffer) {
  const view = new DataView(buffer);
  return {
    seq: view.getUint32(0, true),
    x: view.getUint32(4, true),
    y: view.getUint32(8, true),
    width: view.getUint32(12, true),
    height: view.getUint32(16, true),
    pixels: new Uint8ClampedArray(buffer, HEADER_BYTES),
  };
}

let socket: WebSocket | null = null;
let frameListener: (frame: Frame) => void = () => {};
const pendingGeometry = new Map<number, FrameGeometry>();

export function onFrame(listener: (frame: Frame) => void): void {
  frameListener = listener;
}

export function send(message: ClientMessage): void {
  if (socket?.readyState === WebSocket.OPEN) socket.send(JSON.stringify(message));
}

function handleMessage(message: ServerMessage): void {
  const editor = useEditor.getState();
  switch (message.type) {
    case "state":
      useEditor.setState({
        projectName: message.project_name,
        scenes: message.scenes,
        currentScene: message.current_scene,
        tree: message.tree,
        selection: message.selection,
        resolution: message.resolution,
        canUndo: message.can_undo,
        canRedo: message.can_redo,
      });
      break;
    case "geometry":
      pendingGeometry.set(message.seq, {
        seq: message.seq,
        frameWidth: message.frame_width,
        frameHeight: message.frame_height,
        bounds: message.bounds,
      });
      break;
    case "notice":
      editor.addToast({ level: message.level, text: message.text, action: message.action });
      break;
    case "refused":
      editor.addToast({ level: "warning", text: message.reason, action: null });
      break;
    case "session_replaced":
      useEditor.setState({ sessionReplaced: true });
      socket?.close();
      break;
  }
}

export function connect(secret: string): void {
  socket = new WebSocket(`ws://${location.host}/ws?secret=${secret}`);
  socket.binaryType = "arraybuffer";
  socket.onmessage = (event) => {
    if (typeof event.data === "string") {
      handleMessage(JSON.parse(event.data) as ServerMessage);
      return;
    }
    const parsed = parseFrame(event.data as ArrayBuffer);
    const geometry = pendingGeometry.get(parsed.seq) ?? null;
    pendingGeometry.delete(parsed.seq);
    frameListener({ ...parsed, geometry });
    send({ type: "frame_ack", seq: parsed.seq });
  };
}
