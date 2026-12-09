import { parseFrame } from "../canvas/frameDecoder";
import { changedFields, keepEntries, keepShared } from "./mergeState";
import type { ClientMessage } from "./generated/ClientMessage";
import type { ServerMessage } from "./generated/ServerMessage";
import { shortestReference } from "../elements/reference";
import { promptControl } from "../console/promptControl";
import { heartbeat } from "./heartbeat";
import { type FrameGeometry, useEditor } from "./store";

const SECRET_KEY = "fairyflow-secret";

let pendingCompletions: ((result: { from: number; items: string[] }) => void) | null = null;
let pendingHistory: ((entries: string[]) => void) | null = null;

export function requestCompletions(
  text: string,
  cursor: number,
): Promise<{ from: number; items: string[] }> {
  return new Promise((resolve) => {
    pendingCompletions?.({ from: cursor, items: [] });
    pendingCompletions = resolve;
    send({ type: "console_complete", text, cursor });
  });
}

/** The current scene's history, oldest first. */
export function requestHistory(): Promise<string[]> {
  return new Promise((resolve) => {
    pendingHistory?.([]);
    pendingHistory = resolve;
    send({ type: "console_history" });
  });
}

/** The secret this window connected with, for opening the present window. */
export function secret(): string | null {
  return currentSecret;
}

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

export { parseFrame } from "../canvas/frameDecoder";

let socket: WebSocket | null = null;
let currentSecret: string | null = null;

/** The answer of `POST /import` for one file. */
export interface ImportResult {
  path?: string;
  w?: number;
  h?: number;
  error?: string;
}

/** Uploads one file into the project's `assets` folder (research R-07). */
export async function importFile(file: File): Promise<ImportResult> {
  const query = new URLSearchParams({ secret: currentSecret ?? "", name: file.name });
  try {
    const response = await fetch(`/import?${query}`, { method: "POST", body: file });
    if (response.status === 401 || response.status === 403) {
      return { error: "The editor refused the upload." };
    }
    if (response.status === 413) {
      return {
        error: `${file.name}: files over 50 MB are not copied. Type its path in the image dialog to link it instead.`,
      };
    }
    return (await response.json()) as ImportResult;
  } catch {
    return { error: `${file.name} could not be uploaded.` };
  }
}
let elementMessages = 0;
let viewport: Extract<ClientMessage, { type: "viewport" }> | null = null;
let frameListener: (frame: Frame) => void = () => {};
const pendingGeometry = new Map<number, FrameGeometry>();

export function onFrame(listener: (frame: Frame) => void): void {
  frameListener = listener;
}

export function send(message: ClientMessage): void {
  // The size is not an edit: each new connection is told the latest one when it opens.
  if (message.type === "viewport") viewport = message;
  // Nothing is sent while the connection is lost: it would not be saved (FR-027).
  if (useEditor.getState().connection !== "open") return;
  if (socket?.readyState === WebSocket.OPEN) socket.send(JSON.stringify(message));
}

let heartbeatTimers: number[] = [];
let lastMessageAt = 0;
let everOpened = false;

function stopHeartbeat(): void {
  for (const timer of heartbeatTimers) window.clearInterval(timer);
  heartbeatTimers = [];
}

/** Marks the connection lost and lets go of the socket, so nothing more comes from it. */
function lose(reason: "closed" | "silent" | "unreachable" | "restarted"): void {
  stopHeartbeat();
  const old = socket;
  socket = null;
  if (old) {
    old.onopen = old.onmessage = old.onclose = null;
    old.close();
  }
  if (!useEditor.getState().sessionReplaced) useEditor.setState({ connection: "lost", lostReason: reason });
}

function startHeartbeat(ws: WebSocket): void {
  const { intervalMs, timeoutMs } = heartbeat();
  lastMessageAt = Date.now();
  heartbeatTimers.push(
    window.setInterval(() => {
      if (ws.readyState === WebSocket.OPEN) ws.send(JSON.stringify({ type: "ping" }));
    }, intervalMs),
    window.setInterval(
      () => {
        if (Date.now() - lastMessageAt > timeoutMs) lose("silent");
      },
      Math.max(50, Math.min(intervalMs, timeoutMs / 4)),
    ),
  );
}

/** Tries the connection again with the same key; no background retrying (clarification). */
export function reconnect(): void {
  if (currentSecret) connect(currentSecret);
}

function handleMessage(message: ServerMessage): void {
  const editor = useEditor.getState();
  switch (message.type) {
    case "tracks":
      useEditor.setState({ tracks: message.rows });
      break;
    case "thumbnail":
      if (message.scene === editor.currentScene) {
        useEditor.setState({
          thumbnails: { ...editor.thumbnails, [message.segment]: message.png },
        });
      }
      break;
    case "image_thumbnail":
      useEditor.setState({
        imageThumbs: { ...editor.imageThumbs, [message.path]: message.png },
      });
      break;
    case "edit_hint":
      useEditor.setState({ editHint: message.text });
      break;
    case "key_selection":
      useEditor.setState({ keySelection: message.picks });
      break;
    case "selection":
      if (editor.selection.join() !== message.selection.join()) {
        useEditor.setState({ selection: message.selection });
      }
      if (editor.slideSelected !== message.slide_selected) {
        useEditor.setState({ slideSelected: message.slide_selected });
      }
      break;
    case "state":
      if (message.current_scene !== editor.currentScene) {
        useEditor.setState({ thumbnails: {}, swatches: {} });
      }
      // The key selection belongs to one segment of one scene.
      if (
        message.current_scene !== editor.currentScene ||
        message.segments[message.current_segment]?.id !== editor.segments[editor.currentSegment]?.id
      ) {
        useEditor.setState({ keySelection: [] });
      }
      document.title = message.project_name
        ? `${message.project_name} — FairyFlow`
        : "FairyFlow";
      // Only what changed is set, so unchanged trees and lists keep their objects (FR-009a).
      useEditor.setState(
        changedFields(useEditor.getState(), {
          segments: message.segments,
          currentSegment: message.current_segment,
          record: message.record,
          projectName: message.project_name,
          scenes: message.scenes,
          currentScene: message.current_scene,
          tree: message.tree,
          selection: message.selection,
          slideSelected: message.slide_selected,
          viewMode: message.view_mode,
          resolution: message.resolution,
          canUndo: message.can_undo,
          canRedo: message.can_redo,
          palette: message.palette,
          generators: message.generators,
          nodeEdit: message.node_edit,
        }),
      );
      // A double-click on a path shows its nodes: that is the node tool (feature 012, FR-009).
      if (message.node_edit && useEditor.getState().tool === "select") {
        useEditor.setState({ tool: "node", toolLocked: false });
      }
      break;
    case "geometry":
      pendingGeometry.set(message.seq, {
        seq: message.seq,
        frameWidth: message.frame_width,
        frameHeight: message.frame_height,
        bounds: message.bounds,
        visible: message.visible,
        segment: message.segment,
        ms: message.ms,
        playing: message.playing,
        preparing: message.preparing,
        overlay: message.overlay,
        cameraFrame: message.camera_frame,
      });
      break;
    case "project_file": {
      const open = editor.projectFile;
      useEditor.setState({
        projectFile: {
          file: message.file,
          saved: message.text,
          digest: message.digest,
          version: (open?.version ?? 0) + 1,
          error: null,
          conflict: null,
          saving: false,
        },
      });
      break;
    }
    case "project_file_saved":
      if (editor.projectFile?.file === message.file) {
        // Saved: the editor closes (research R-14).
        useEditor.setState({ projectFile: null });
      }
      break;
    case "project_file_error":
      if (editor.projectFile?.file === message.file) {
        useEditor.setState({
          projectFile: {
            ...editor.projectFile,
            saving: false,
            error: { line: message.line, message: message.message },
          },
        });
      }
      break;
    case "project_file_conflict":
      if (editor.projectFile?.file === message.file) {
        useEditor.setState({
          projectFile: { ...editor.projectFile, saving: false, conflict: message.digest },
        });
      }
      break;
    case "editor_opened":
      // An existing element's editor is the Text tab (feature 012, FR-014).
      if (!message.pending) useEditor.setState({ panelTab: "text" });
      useEditor.setState({
        markupOpening: false,
        markup: {
          id: message.id,
          kind: message.kind,
          source: message.source,
          language: message.language,
          languages: message.languages,
          pending: message.pending,
        },
        markupProblem: null,
      });
      break;
    case "editor_error":
      useEditor.setState({ markupProblem: message.problem });
      break;
    case "editor_closed":
      useEditor.setState({ markup: null, markupProblem: null });
      break;
    case "notice":
      editor.addToast({
        level: message.level,
        text: message.text,
        action: message.action,
        location: message.location,
      });
      break;
    case "refused":
      // Only edits made in the interface arrive here. A console command reports in its log.
      if (message.request === "new_drawing" && editor.newDrawing) {
        useEditor.setState({ newDrawing: { pending: false, error: message.reason } });
        break;
      }
      if (message.request === `rename_${editor.pendingRename?.target}` && editor.pendingRename) {
        useEditor.setState({
          renameError: { ...editor.pendingRename, message: message.reason },
          pendingRename: null,
        });
        break;
      }
      editor.addToast({ level: "warning", text: message.reason, action: null });
      break;
    case "console_line":
      editor.appendConsoleLine(message.kind, message.text, message.locations);
      break;
    case "console_state":
      useEditor.setState({ consoleState: message.state });
      break;
    case "console_finished":
      if (message.ok && promptControl.clearOnSuccess) promptControl.clear();
      promptControl.clearOnSuccess = false;
      break;
    case "console_preview":
      useEditor.setState({ previewBounds: message.bounds });
      break;
    case "console_completions":
      pendingCompletions?.({ from: message.from, items: message.items });
      pendingCompletions = null;
      break;
    case "console_history":
      pendingHistory?.(message.entries);
      pendingHistory = null;
      break;
    case "trust_question":
      useEditor.setState({
        trustQuestion: {
          folder: message.folder,
          files: message.files,
          changes: message.changes,
        },
      });
      break;
    case "code_status":
      useEditor.setState({
        codeStatus: { state: message.state, error: message.error, location: message.location },
        // A question that no longer applies goes away.
        ...(message.state === "untrusted" ? {} : { trustQuestion: null }),
      });
      break;
    case "hit_result":
      if (editor.pick) {
        // A click on an empty part of the slide picks the slide itself.
        editor.pick.onPick(message.id ? (message.part ?? message.id) : "slide");
        useEditor.setState({ pick: null });
        send({ type: "pick_mode", on: false });
        break;
      }
      if (message.id) promptControl.insert(shortestReference(editor.tree, message.id));
      break;
    case "swatches":
      // Unchanged entries keep their objects, so only the changed rows draw again.
      useEditor.setState({ swatches: keepEntries(editor.swatches, message.swatches) });
      break;
    case "properties":
      // Resent on every frame while dragging or playing: unchanged parts keep their objects.
      useEditor.setState({ panel: keepShared(editor.panel, message.view) });
      break;
    case "styles":
      useEditor.setState({ styles: message.styles });
      break;
    case "style_rows":
      useEditor.setState({ styleView: message.view });
      break;
    case "tool_styles":
      useEditor.setState({ toolStyles: message.styles });
      break;
    case "property_error":
      useEditor.setState({
        panelOutcomes: {
          ...editor.panelOutcomes,
          [message.request]: { status: "error", text: message.text },
        },
      });
      break;
    case "property_applied":
      useEditor.setState({
        panelOutcomes: { ...editor.panelOutcomes, [message.request]: { status: "applied" } },
      });
      break;
    case "file_status":
      useEditor.setState({ files: Object.fromEntries(message.files.map((f) => [f.path, f])) });
      break;
    case "problems":
      useEditor.setState({ problems: message.items });
      break;
    case "element_message":
      useEditor.setState({
        elementMessage: {
          key: ++elementMessages,
          id: message.id,
          text: message.text,
          bounds: message.bounds,
        },
      });
      break;
    case "drawing_created":
      useEditor.setState({ newDrawing: null });
      break;
    case "copy_drawings_question":
      useEditor.setState({
        copyDrawingsQuestion: { request: message.request, count: message.count },
      });
      break;
    case "confirm_break":
      useEditor.setState({
        confirmBreak: { text: message.text, references: message.references, command: message.command },
      });
      break;
    case "confirm_program":
      useEditor.setState({
        programQuestion: {
          request: message.request,
          id: message.id,
          extension: message.extension,
          program: message.program,
          origin: message.origin,
          bounds: message.bounds,
        },
      });
      break;
    case "tool_finished":
      // Only for the tool choice that made it: a late answer must not undo a newer choice.
      if (
        editor.tool === message.tool &&
        editor.toolSession === message.session &&
        !editor.toolLocked
      ) {
        editor.setTool("select");
      }
      break;
    case "dry_run_result":
      useEditor.setState({
        dryRun: {
          seq: message.seq,
          error: message.error,
          births: message.births,
          cells: message.cells,
          extraRows: message.extra_rows,
        },
      });
      break;
    case "assets":
      useEditor.setState({ assets: message.files });
      break;
    case "asset_preview":
      useEditor.setState({
        assetPreview: {
          path: message.path,
          png: message.png,
          w: message.w,
          h: message.h,
          error: message.error,
        },
      });
      break;
    case "image_checked":
      useEditor.setState({
        imageCheck: { path: message.path, error: message.error, w: message.w, h: message.h },
      });
      break;
    case "session_replaced":
      useEditor.setState({ sessionReplaced: true });
      stopHeartbeat();
      socket?.close();
      break;
    case "expression_checked":
      useEditor.setState({ expressionCheck: { request: message.request, error: message.error, value: message.value },
      });
      break;
    case "pong":
      break;
  }
}

export function connect(secret: string): void {
  currentSecret = secret;
  stopHeartbeat();
  const ws = new WebSocket(`ws://${location.host}/ws?secret=${secret}`);
  socket = ws;
  ws.binaryType = "arraybuffer";
  let opened = false;
  ws.onopen = () => {
    opened = true;
    everOpened = true;
    useEditor.setState({ connection: "open", lostReason: null });
    if (viewport) send(viewport);
    startHeartbeat(ws);
  };
  ws.onclose = () => {
    if (socket !== ws) return;
    if (opened) return lose("closed");
    if (!everOpened) {
      // The page came from this server a moment ago, so it refused the key (R-14).
      socket = null;
      useEditor.setState({ connection: "refused" });
      return;
    }
    // A reconnect that failed: a server answering pages but refusing the key was restarted.
    void fetch("/", { cache: "no-store" }).then(
      (response) => lose(response.ok ? "restarted" : "unreachable"),
      () => lose("unreachable"),
    );
  };
  ws.onmessage = (event) => {
    lastMessageAt = Date.now();
    if (typeof event.data === "string") {
      handleMessage(JSON.parse(event.data) as ServerMessage);
      return;
    }
    const parsed = parseFrame(event.data as ArrayBuffer);
    // The geometry goes with the first part of a frame.
    const geometry = pendingGeometry.get(parsed.seq) ?? null;
    pendingGeometry.delete(parsed.seq);
    frameListener({ ...parsed, geometry });
    if (parsed.remaining === 0) send({ type: "frame_ack", seq: parsed.seq });
  };
}
