import { create } from "zustand";
import type { ConsoleLineKind } from "./generated/ConsoleLineKind";
import type { ConsoleStateName } from "./generated/ConsoleStateName";
import type { EditorProblem } from "./generated/EditorProblem";
import type { ElementBounds } from "./generated/ElementBounds";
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
}

export type RenameTarget = "element" | "scene" | "cue";

export interface PendingRename {
  target: RenameTarget;
  id: string;
  name: string;
}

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
  tracks: TrackRow[];
  thumbnails: Record<string, string>;
  editHint: string | null;
  /** The rename made in the interface that the server has not refused. */
  pendingRename: PendingRename | null;
  /** A refused rename made in the interface, shown at the item being renamed. */
  renameError: (PendingRename & { message: string }) | null;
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
  tracks: [],
  thumbnails: {},
  editHint: null,
  pendingRename: null,
  renameError: null,
  appendConsoleLine: (kind, text) =>
    set({ consoleLog: [...get().consoleLog, { id: nextLine++, kind, text }].slice(-MAX_LOG) }),
  setTool: (tool) => set({ tool }),
  setFocusArea: (focusArea) => set({ focusArea }),
  addToast: (toast) => {
    const id = nextToast++;
    set({ toasts: [...get().toasts, { ...toast, id }] });
    setTimeout(() => get().removeToast(id), TOAST_MS);
  },
  removeToast: (id) => set({ toasts: get().toasts.filter((t) => t.id !== id) }),
}));
