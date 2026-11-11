import { send } from "./client";
import { create } from "zustand";
import type { ConsoleLineKind } from "./generated/ConsoleLineKind";
import type { ConsoleStateName } from "./generated/ConsoleStateName";
import type { ConfirmOrigin } from "./generated/ConfirmOrigin";
import type { EditorProblem } from "./generated/EditorProblem";
import type { FileStatusRow } from "./generated/FileStatusRow";
import type { Problem } from "./generated/Problem";
import type { ElementBounds } from "./generated/ElementBounds";
import type { Overlay } from "./generated/Overlay";
import type { PanelView } from "./generated/PanelView";
import type { NoticeAction } from "./generated/NoticeAction";
import type { NoticeLevel } from "./generated/NoticeLevel";
import type { SceneRow } from "./generated/SceneRow";
import type { SegmentRow } from "./generated/SegmentRow";
import type { Tool } from "./generated/Tool";
import type { TrackRow } from "./generated/TrackRow";
import type { TreeRow } from "./generated/TreeRow";

export interface LogLine {
  id: number;
  kind: ConsoleLineKind;
  text: string;
}

export type FocusArea = "canvas" | "tree" | "scenes";

export interface Toast {
  id: number;
  level: NoticeLevel;
  text: string;
  action: NoticeAction | null;
}

export interface FrameGeometry {
  seq: number;
  frameWidth: number;
  frameHeight: number;
  bounds: ElementBounds[];
  segment: number;
  ms: number;
  playing: boolean;
  overlay: Overlay | null;
}

export type RenameTarget = "element" | "scene" | "cue";

export interface PendingRename {
  target: RenameTarget;
  id: string;
  name: string;
  /** Set when the rename came from the properties panel, which shows its own error. */
  origin?: "panel";
}

export interface ElementMessage {
  /** Distinguishes repeated messages with the same text. */
  key: number;
  id: string;
  text: string;
  bounds: ElementBounds | null;
}

/** A question whether a program the project names may start. */
export interface ProgramQuestion {
  request: number;
  id: string | null;
  extension: string;
  program: string[];
  origin: ConfirmOrigin;
  bounds: ElementBounds | null;
}

/** A relation popover waiting for a canvas or tree click to pick its reference. */
export interface PickRequest {
  /** Receives the picked reference as a console expression, such as `box1` or `code1.line(3)`. */
  onPick(reference: string): void;
}

/** What happened to a panel change, by request number. */
export type PanelOutcome = { status: "pending" } | { status: "applied" } | { status: "error"; text: string };

export interface MarkupSession {
  id: string;
  kind: string;
  source: string;
  language: string;
  languages: string[];
}

interface EditorState {
  projectName: string;
  scenes: SceneRow[];
  currentScene: string;
  tree: TreeRow[];
  selection: string[];
  resolution: [number, number];
  canUndo: boolean;
  canRedo: boolean;
  /** Geometry of the frame currently on screen. */
  geometry: FrameGeometry | null;
  sessionReplaced: boolean;
  tool: Tool;
  focusArea: FocusArea;
  toasts: Toast[];
  consoleLog: LogLine[];
  consoleState: ConsoleStateName;
  previewBounds: ElementBounds[];
  prologueQuestion: string | null;
  markup: MarkupSession | null;
  markupProblem: EditorProblem | null;
  segments: SegmentRow[];
  currentSegment: number;
  record: boolean;
  /** The path or arrow in node editing, if any. */
  nodeEdit: string | null;
  tracks: TrackRow[];
  thumbnails: Record<string, string>;
  editHint: string | null;
  /** The rename made in the interface that the server has not refused. */
  pendingRename: PendingRename | null;
  /** A refused rename made in the interface, shown at the item being renamed. */
  renameError: (PendingRename & { message: string }) | null;
  /** Status of image files in use, by the path written on the element. */
  files: Record<string, FileStatusRow>;
  problems: Problem[];
  elementMessage: ElementMessage | null;
  programQuestion: ProgramQuestion | null;
  /** The New drawing dialog: closed, open, or waiting for the server, with its refusal. */
  newDrawing: { pending: boolean; error: string | null } | null;
  /** What the properties panel shows, from the server. */
  panel: PanelView | null;
  /** Outcomes of panel changes, by request number. */
  panelOutcomes: Record<number, PanelOutcome>;
  /** Set while a relation popover picks its reference. */
  pick: PickRequest | null;
  appendConsoleLine(kind: ConsoleLineKind, text: string): void;
  setTool(tool: Tool): void;
  setFocusArea(area: FocusArea): void;
  addToast(toast: Omit<Toast, "id">): void;
  removeToast(id: number): void;
}

const TOAST_MS = 6000;
const MAX_LOG = 2000;
let nextToast = 1;
let nextLine = 1;

export const useEditor = create<EditorState>((set, get) => ({
  projectName: "",
  scenes: [],
  currentScene: "",
  tree: [],
  selection: [],
  resolution: [1920, 1080],
  canUndo: false,
  canRedo: false,
  geometry: null,
  sessionReplaced: false,
  tool: "select",
  focusArea: "canvas",
  toasts: [],
  consoleLog: [],
  consoleState: "idle",
  previewBounds: [],
  prologueQuestion: null,
  markup: null,
  markupProblem: null,
  segments: [],
  currentSegment: 0,
  record: false,
  nodeEdit: null,
  tracks: [],
  thumbnails: {},
  editHint: null,
  pendingRename: null,
  renameError: null,
  files: {},
  problems: [],
  elementMessage: null,
  programQuestion: null,
  newDrawing: null,
  panel: null,
  panelOutcomes: {},
  pick: null,
  appendConsoleLine: (kind, text) =>
    set({ consoleLog: [...get().consoleLog, { id: nextLine++, kind, text }].slice(-MAX_LOG) }),
  setTool: (tool) =>
    set((state) => {
      // Leaving the pen finishes its path, open.
      if (state.tool === "pen" && tool !== "pen") send({ type: "pen_finish", close: false });
      return { tool };
    }),
  setFocusArea: (focusArea) => set({ focusArea }),
  addToast: (toast) => {
    const id = nextToast++;
    set({ toasts: [...get().toasts, { ...toast, id }] });
    setTimeout(() => get().removeToast(id), TOAST_MS);
  },
  removeToast: (id) => set({ toasts: get().toasts.filter((t) => t.id !== id) }),
}));
