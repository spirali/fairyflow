import { send } from "./client";
import { create } from "zustand";
import type { ExpressionError } from "./generated/ExpressionError";
import type { CodeLocation } from "./generated/CodeLocation";
import type { CodeStateName } from "./generated/CodeStateName";
import type { ConsoleLineKind } from "./generated/ConsoleLineKind";
import type { ConsoleStateName } from "./generated/ConsoleStateName";
import type { ConfirmOrigin } from "./generated/ConfirmOrigin";
import type { EditorProblem } from "./generated/EditorProblem";
import type { FileStatusRow } from "./generated/FileStatusRow";
import type { Problem } from "./generated/Problem";
import type { ElementBounds } from "./generated/ElementBounds";
import type { FileChange } from "./generated/FileChange";
import type { CameraFrameView } from "./generated/CameraFrameView";
import type { Overlay } from "./generated/Overlay";
import type { ViewMode } from "./generated/ViewMode";
import type { PanelView } from "./generated/PanelView";
import type { PaletteEntry } from "./generated/PaletteEntry";
import type { NoticeAction } from "./generated/NoticeAction";
import type { NoticeLevel } from "./generated/NoticeLevel";
import type { SceneRow } from "./generated/SceneRow";
import type { SegmentRow } from "./generated/SegmentRow";
import type { Swatch } from "./generated/Swatch";
import type { Tool } from "./generated/Tool";
import type { AssetFile } from "./generated/AssetFile";
import type { BirthBadge } from "./generated/BirthBadge";
import type { TrackRow } from "./generated/TrackRow";
import type { KeyPickRow } from "./generated/KeyPickRow";
import type { TreeRow } from "./generated/TreeRow";
import type { PanelTab } from "./generated/PanelTab";
import type { ProjectFile } from "./generated/ProjectFile";
import type { StyleSummary } from "./generated/StyleSummary";
import type { StyleView } from "./generated/StyleView";

export interface LogLine {
  id: number;
  kind: ConsoleLineKind;
  text: string;
  /** The places in project code the line names, the innermost last (feature 029). */
  locations: CodeLocation[];
}

/** Where the project's code stands. */
export interface CodeStatus {
  state: CodeStateName;
  error: string | null;
  location: CodeLocation | null;
}

/** The question whether to trust the project folder's code. */
export interface TrustQuestionState {
  folder: string;
  files: string[];
  changes: FileChange[];
}

/** Whether the project's code is trusted: it runs, or is about to. */
export function codeTrusted(status: CodeStatus | null): boolean {
  return status !== null && ["loading", "loaded", "failed"].includes(status.state);
}

export type FocusArea = "canvas" | "tree" | "scenes" | "timeline";

export interface Toast {
  id: number;
  level: NoticeLevel;
  text: string;
  action: NoticeAction | null;
  /** The place in project code the text names (feature 029). */
  location?: CodeLocation | null;
}

export interface FrameGeometry {
  seq: number;
  frameWidth: number;
  frameHeight: number;
  bounds: ElementBounds[];
  /** The part of each clipped selected element that shows (feature 032). */
  visible: ElementBounds[];
  segment: number;
  ms: number;
  playing: boolean;
  /** Play is waiting for the functions its bindings call to be baked (feature 021). */
  preparing: boolean;
  overlay: Overlay | null;
  /** The camera of the selected zoom group or slide, in the flat view (feature 036). */
  cameraFrame: CameraFrameView | null;
}

export interface ProjectFileState {
  file: ProjectFile;
  /** The text as opened or last saved, and its digest on disk. */
  saved: string;
  digest: string;
  /** Bumped when the server sends new text, so the editor reloads it. */
  version: number;
  error: { line: number | null; message: string } | null;
  /** The file changed on disk since it was opened: its new digest. */
  conflict: string | null;
  saving: boolean;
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

/** A question whether the copies of drawings get their own `.kra` files (feature 016). */
export interface CopyDrawingsQuestionState {
  request: number;
  count: number;
}

/** A field waiting for a canvas or tree click to pick the element it refers to. */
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
  /** A new element that is not in the document until the editor closes. */
  pending: boolean;
}

/** Arrange in grid's fields (data-model.md "Grid Settings"). */
export interface GridFields {
  source: "selection" | "copies";
  cols: number;
  rows: number;
  gapX: number;
  gapY: number;
  /** `null` is the largest child. */
  cell: [number, number] | null;
  origin: [number, number];
  order: "rows" | "columns";
  by: "position" | "id";
  group: boolean;
}

/** Stagger births' fields (data-model.md "Stagger Settings"). */
export interface StaggerFields {
  start: number;
  order: "top" | "left" | "id";
  fade: boolean;
  cues: boolean;
}

/** An open Arrange in grid or Stagger births popover (data-model.md). */
export type PopoverState =
  | { kind: "grid"; targets: string[]; fields: GridFields; anchor: { x: number; y: number } }
  | { kind: "stagger"; targets: string[]; fields: StaggerFields; anchor: { x: number; y: number } };

/** The latest dry run's answer for the open popover. */
export interface DryRunState {
  seq: number;
  error: string | null;
  births: BirthBadge[];
  cells: ElementBounds[];
  extraRows: number;
}

export interface AssetPreviewState {
  path: string;
  png: string | null;
  w: number;
  h: number;
  error: string | null;
}

export interface EditorState {
  projectName: string;
  scenes: SceneRow[];
  currentScene: string;
  tree: TreeRow[];
  selection: string[];
  /** The slide itself is selected (feature 036). */
  slideSelected: boolean;
  /** How the canvas shows zoom groups and the slide camera (feature 036). */
  viewMode: ViewMode;
  resolution: [number, number];
  canUndo: boolean;
  canRedo: boolean;
  /** The project colors, in file order (feature 015). */
  palette: PaletteEntry[];
  /** The registered component generators (feature 023). */
  generators: string[];
  /** Geometry of the frame currently on screen. */
  geometry: FrameGeometry | null;
  sessionReplaced: boolean;
  /** The connection to the editor's server (feature 015, US5). */
  connection: "connecting" | "open" | "lost" | "refused" | "no-key";
  /** Why the connection is lost, or why a reconnect failed. */
  lostReason: "closed" | "silent" | "unreachable" | "restarted" | null;
  tool: Tool;
  /** The tool stays active after each element (FR-003a). */
  toolLocked: boolean;
  /** Counts tool choices; a `tool_finished` from an earlier choice is ignored. */
  toolSession: number;
  /** The image tool's dialog is open; choosing a file there places it at once. */
  imageDialogOpen: boolean;
  /** A text or code tool click was sent and its editor has not opened yet. */
  markupOpening: boolean;
  assets: AssetFile[] | null;
  assetPreview: AssetPreviewState | null;
  imageCheck: { path: string; error: string | null; w: number | null; h: number | null } | null;
  popover: PopoverState | null;
  dryRun: DryRunState | null;
  paletteOpen: boolean;
  groupMenuOpen: boolean;
  focusArea: FocusArea;
  toasts: Toast[];
  consoleLog: LogLine[];
  consoleState: ConsoleStateName;
  previewBounds: ElementBounds[];
  trustQuestion: TrustQuestionState | null;
  codeStatus: CodeStatus | null;
  markup: MarkupSession | null;
  markupProblem: EditorProblem | null;
  segments: SegmentRow[];
  currentSegment: number;
  record: boolean;
  /** The path or arrow in node editing, if any. */
  nodeEdit: string | null;
  tracks: TrackRow[];
  /** Keyframes picked in the timeline, in the current segment (feature 013). */
  keySelection: KeyPickRow[];
  /** Groups collapsed in the element tree; the timeline folds them the same way. */
  treeCollapsed: ReadonlySet<string>;
  /** Elements whose tracks are folded into their header row in the timeline. */
  tracksFolded: ReadonlySet<string>;
  /** The amount the Wait and Remove time buttons use, in seconds. */
  timeAmount: number;
  thumbnails: Record<string, string>;
  /** The colors of the current scene's elements at the playhead, by ID (feature 026). */
  swatches: Record<string, Swatch>;
  /** Each image file's thumbnail, by the path written on the element; `null` if unreadable. */
  imageThumbs: Record<string, string | null>;
  editHint: string | null;
  /** The latest answer to a `check_expression` request (feature 017). */
  expressionCheck: { request: number; error: ExpressionError | null; value: string | null } | null;
  /** The rename made in the interface that the server has not refused. */
  pendingRename: PendingRename | null;
  /** A refused rename made in the interface, shown at the item being renamed. */
  renameError: (PendingRename & { message: string }) | null;
  /** Status of image files in use, by the path written on the element. */
  files: Record<string, FileStatusRow>;
  problems: Problem[];
  elementMessage: ElementMessage | null;
  programQuestion: ProgramQuestion | null;
  /** A component edit that would break references, waiting for the author (feature 023). */
  confirmBreak: { text: string; references: string[]; command: string } | null;
  copyDrawingsQuestion: CopyDrawingsQuestionState | null;
  /** The New drawing dialog: closed, open, or waiting for the server, with its refusal. */
  newDrawing: { pending: boolean; error: string | null } | null;
  /** What the properties panel shows, from the server. */
  panel: PanelView | null;
  /** The Properties panel's open tab (feature 012); kept across selections when it applies. */
  panelTab: PanelTab | null;
  /** The open tab of the selected slide, kept apart from `panelTab` (feature 036). */
  slidePanelTab: PanelTab | null;
  /** Fold sections the user opened or closed, by `<element id>:<section>` (feature 036). */
  folds: Record<string, boolean>;
  /** The Styles window is open. */
  stylesOpen: boolean;
  /** The project's styles, built-in ones first, and the one the Styles window shows (feature 028). */
  styles: StyleSummary[];
  styleView: StyleView | null;
  /** The style each creation tool gives new elements, where it is not the built-in one. */
  toolStyles: Partial<Record<Tool, string>>;
  /** The name prompt of "New style from selection" is open. */
  newStylePrompt: boolean;
  /** Palette requests to the Variables section: add a variable, or rename or remove one (counter so repeats count). */
  variablesRequest: { action: "add" | "rename" | "remove"; name: string | null; n: number } | null;
  /** project.toml or prologue.py open in the editor (feature 012, research R-14). */
  projectFile: ProjectFileState | null;
  /** Outcomes of panel changes, by request number. */
  panelOutcomes: Record<number, PanelOutcome>;
  /** Set while a field waits for a picked element. */
  pick: PickRequest | null;
  /** True while Ctrl is held and the console prompt has focus: a slide click inserts a name. */
  ctrlPick: boolean;
  appendConsoleLine(kind: ConsoleLineKind, text: string, locations?: CodeLocation[]): void;
  /** Chooses a tool. The active tool's key again, or `lock`, locks it; `select` never locks. */
  setTool(tool: Tool, options?: { lock?: boolean }): void;
  setFocusArea(area: FocusArea): void;
  addToast(toast: Omit<Toast, "id">): void;
  removeToast(id: number): void;
}

const TOAST_MS = 6000;
const MAX_LOG = 2000;
let nextToast = 1;
let nextLine = 1;


/** The kind of the element `id` in the tree, if it is there. */
function findKind(rows: TreeRow[], id: string | undefined): string | null {
  for (const row of rows) {
    if (row.id === id) return row.kind;
    const inside = findKind(row.children, id);
    if (inside) return inside;
  }
  return null;
}

/** The state for choosing `tool` (R-02, FR-003a). */
function chooseTool(
  state: EditorState,
  tool: Tool,
  options?: { lock?: boolean },
): Partial<EditorState> {
  // Leaving the pen finishes its path, open.
  if (state.tool === "pen" && tool !== "pen") send({ type: "pen_finish", close: false });
  // The node tool shows the selected path's nodes; leaving it hides them (feature 012, FR-006).
  if (tool === "node" && state.tool !== "node") {
    const [only] = state.selection;
    const isPath = state.selection.length === 1 && findKind(state.tree, only) === "path";
    send({ type: "node_edit", id: isPath ? only : null });
    return { tool, toolLocked: false, imageDialogOpen: false };
  }
  if (state.tool === "node" && tool !== "node" && state.nodeEdit) send({ type: "node_edit", id: null });
  if (tool === "select") {
    return { tool, toolLocked: false, imageDialogOpen: false };
  }
  const again = tool === state.tool;
  const locked = Boolean(options?.lock) || again;
  if (tool === "image") {
    // The image tool asks for a file, which it places at once; it is never kept.
    return { tool, toolLocked: false, imageDialogOpen: true };
  }
  return { tool, toolLocked: locked, imageDialogOpen: false };
}

export const useEditor = create<EditorState>((set, get) => ({
  projectName: "",
  scenes: [],
  currentScene: "",
  tree: [],
  selection: [],
  slideSelected: false,
  viewMode: "as_played",
  resolution: [1920, 1080],
  canUndo: false,
  canRedo: false,
  palette: [],
  generators: [],
  geometry: null,
  sessionReplaced: false,
  connection: "connecting",
  lostReason: null,
  tool: "select",
  toolLocked: false,
  toolSession: 0,
  imageDialogOpen: false,
  markupOpening: false,
  assets: null,
  assetPreview: null,
  imageCheck: null,
  popover: null,
  dryRun: null,
  paletteOpen: false,
  groupMenuOpen: false,
  focusArea: "canvas",
  toasts: [],
  consoleLog: [],
  consoleState: "idle",
  previewBounds: [],
  trustQuestion: null,
  codeStatus: null,
  markup: null,
  markupProblem: null,
  segments: [],
  currentSegment: 0,
  record: false,
  nodeEdit: null,
  tracks: [],
  keySelection: [],
  treeCollapsed: new Set<string>(),
  tracksFolded: new Set<string>(),
  timeAmount: 0.5,
  thumbnails: {},
  swatches: {},
  imageThumbs: {},
  editHint: null,
  expressionCheck: null,
  pendingRename: null,
  renameError: null,
  files: {},
  problems: [],
  elementMessage: null,
  programQuestion: null,
  confirmBreak: null,
  copyDrawingsQuestion: null,
  newDrawing: null,
  panel: null,
  panelTab: null,
  slidePanelTab: null,
  folds: {},
  stylesOpen: false,
  styles: [],
  styleView: null,
  toolStyles: {},
  newStylePrompt: false,
  variablesRequest: null,
  projectFile: null,
  panelOutcomes: {},
  pick: null,
  ctrlPick: false,
  appendConsoleLine: (kind, text, locations = []) =>
    set({
      consoleLog: [...get().consoleLog, { id: nextLine++, kind, text, locations }].slice(-MAX_LOG),
    }),
  setTool: (tool, options) =>
    set((previous) => {
      const state = { ...previous, toolSession: previous.toolSession + 1 };
      return { toolSession: state.toolSession, ...chooseTool(state, tool, options) };
    }),
  setFocusArea: (focusArea) => set({ focusArea }),
  addToast: (toast) => {
    const id = nextToast++;
    set({ toasts: [...get().toasts, { ...toast, id }] });
    setTimeout(() => get().removeToast(id), TOAST_MS);
  },
  removeToast: (id) => set({ toasts: get().toasts.filter((t) => t.id !== id) }),
}));
