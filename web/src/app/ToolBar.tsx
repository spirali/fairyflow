import { useState } from "react";
import { send } from "../connection/client";
import { PresentButton } from "./PresentButton";
import {
  ArrowUpRightIcon,
  BezierCurveIcon,
  CircleIcon,
  CodeIcon,
  CursorIcon,
  FileCodeIcon,
  GearSixIcon,
  ImageIcon,
  type Icon,
  LineSegmentIcon,
  MagnifyingGlassIcon,
  PaintBrushIcon,
  PaletteIcon,
  PenNibIcon,
  PlayIcon,
  PuzzlePieceIcon,
  RectangleIcon,
  SigmaIcon,
  TextTIcon,
} from "@phosphor-icons/react";
import type { Tool } from "../connection/generated/Tool";
import { Popover } from "radix-ui";
import { useEditor } from "../connection/store";
import { LAYOUT_BUTTONS, layoutAction } from "./layoutActions";
import { actions } from "./actions";
import { openNewDrawing } from "./NewDrawingDialog";
import { openProjectFile } from "./ProjectFileEditor";
import { ProblemsButton } from "./ProblemsButton";
import { ToolStyleChip } from "./ToolStyleChip";
import { toggleStyles } from "../properties/StylesWindow";


export const TOOLS: { label: string; icon: Icon; tool: Tool; key: string; consoleName: string }[] = [
  { label: "Select", icon: CursorIcon, tool: "select", key: "V", consoleName: "select" },
  // Feature 012 (design addendum "Node tool"): moves a path's nodes, not the whole path.
  { label: "Node tool", icon: BezierCurveIcon, tool: "node", key: "N", consoleName: "node" },
  { label: "Rectangle", icon: RectangleIcon, tool: "rect", key: "R", consoleName: "Rect()" },
  { label: "Ellipse", icon: CircleIcon, tool: "ellipse", key: "E", consoleName: "Ellipse()" },
  { label: "Line", icon: LineSegmentIcon, tool: "line", key: "L", consoleName: "Line()" },
  { label: "Arrow", icon: ArrowUpRightIcon, tool: "arrow", key: "A", consoleName: "Arrow()" },
  { label: "Path", icon: PenNibIcon, tool: "pen", key: "P", consoleName: "Path()" },
  { label: "Text", icon: TextTIcon, tool: "text", key: "T", consoleName: "Text()" },
  { label: "Code", icon: CodeIcon, tool: "code", key: "C", consoleName: "Code()" },
  { label: "Math", icon: SigmaIcon, tool: "math", key: "M", consoleName: "Math()" },
  { label: "Image", icon: ImageIcon, tool: "image", key: "I", consoleName: "Image()" },
];

const LAYOUT_TIPS: Record<string, string> = {
  "insert.group": "Group (wraps the selection)",
  "insert.column": "Column (wraps the selection, or adds an empty column)",
  "insert.row": "Row (wraps the selection, or adds an empty row)",
};

/** Group, Column and Row: wrap the selection, or add an empty run (feature 018). */
function LayoutButtons() {
  // Only what the buttons depend on, so that frames and drags do not re-render the toolbar.
  useEditor((s) => s.selection);
  useEditor((s) => s.tree);
  // What the core would accept for the selection (feature 024).
  useEditor((s) => s.panel?.layout_actions);
  const state = useEditor.getState();
  return (
    <>
      {LAYOUT_BUTTONS.map((id) => {
        const action = actions().find((a) => a.id === id);
        if (!action) return null;
        const enabled = action.enabled(state);
        const IconType = action.icon;
        return (
          <button
            key={id}
            type="button"
            data-testid={`layout-button-${id.split(".")[1]}`}
            aria-label={action.label}
            title={enabled === true ? LAYOUT_TIPS[id] : enabled}
            disabled={enabled !== true}
            onClick={() => action.run()}
            className="grid h-[30px] w-8 place-items-center rounded-sm border border-transparent text-neutral-300 hover:bg-neutral-800 disabled:cursor-not-allowed disabled:text-neutral-600 disabled:hover:bg-transparent"
          >
            <IconType size={16} />
          </button>
        );
      })}
    </>
  );
}

/** Opens prologue.py, with a mark when the project's code is not what is running (R-10). */
function PrologueButton() {
  const state = useEditor((s) => s.codeStatus?.state);
  const mark =
    state === "failed"
      ? { color: "var(--color-danger)", text: "failed to load" }
      : state === "untrusted"
        ? { color: "var(--color-neutral-500)", text: "not trusted" }
        : null;
  return (
    <button
      type="button"
      data-testid="edit-prologue"
      title={mark ? `Prologue (prologue.py) · ${mark.text}` : "Prologue (prologue.py)"}
      aria-label="Prologue"
      onClick={() => openProjectFile("prologue")}
      className="relative grid h-[28px] w-8 place-items-center rounded-sm text-neutral-300 hover:bg-neutral-800"
    >
      <FileCodeIcon size={14} />
      {mark && (
        <span
          data-testid="code-mark"
          data-state={state}
          className="absolute right-[5px] bottom-[4px] h-[6px] w-[6px] rounded-full"
          style={{ background: mark.color }}
        />
      )}
    </button>
  );
}

/** The generators of programmable components: picking one adds a component to the slide. */
function ComponentMenu() {
  const generators = useEditor((s) => s.generators);
  const [open, setOpen] = useState(false);
  return (
    <Popover.Root open={open} onOpenChange={setOpen}>
      <Popover.Trigger asChild>
        <button
          type="button"
          data-testid="component-menu"
          title="Component (Component())"
          aria-label="Component"
          className="grid h-[30px] w-8 place-items-center rounded-sm border border-transparent text-neutral-300 hover:bg-neutral-800 data-[state=open]:border-accent data-[state=open]:bg-accent-900 data-[state=open]:text-accent-200"
        >
          <PuzzlePieceIcon size={16} />
        </button>
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content
          sideOffset={6}
          data-testid="component-list"
          className="z-50 flex min-w-[180px] flex-col gap-[2px] rounded-[10px] bg-surface p-1"
          style={{ boxShadow: "var(--shadow-md)" }}
        >
          {generators.length === 0 ? (
            <p className="m-0 max-w-[240px] p-2 text-[11.5px] text-neutral-400">
              No components registered. Add one with @ff.component in prologue.py.
            </p>
          ) : (
            generators.map((name) => (
              <button
                key={name}
                type="button"
                data-testid={`component-${name}`}
                onClick={() => {
                  setOpen(false);
                  if (useEditor.getState().markup) send({ type: "editor_commit" });
                  layoutAction({ type: "component", generator: name });
                }}
                className="flex items-center gap-2 rounded-sm px-2 py-[5px] text-left text-neutral-200 hover:bg-neutral-800"
              >
                <PuzzlePieceIcon size={14} className="shrink-0 text-neutral-400" />
                {name}
              </button>
            ))
          )}
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
}

export function ToolBar() {
  const active = useEditor((s) => s.tool);
  const locked = useEditor((s) => s.toolLocked);
  const setTool = useEditor((s) => s.setTool);
  const stylesOpen = useEditor((s) => s.stylesOpen);
  const projectName = useEditor((s) => s.projectName);
  const sceneName = useEditor((s) => s.scenes.find((x) => x.id === s.currentScene)?.name ?? "");

  return (
    <header className="flex h-[44px] items-center gap-3 border-b border-neutral-800 bg-surface px-3">
      <div className="flex min-w-[256px] items-center gap-2">
        <span className="grid h-[22px] w-[22px] place-items-center rounded-[6px] border border-accent text-accent">
          <PlayIcon size={12} />
        </span>
        <span className="font-medium text-neutral-100">{projectName}</span>
        <span className="text-neutral-600">/</span>
        <span className="text-neutral-400" data-testid="current-scene-name">
          {sceneName}
        </span>
      </div>
      <div className="flex flex-1 justify-center gap-[2px]">
        {TOOLS.map(({ label, icon: IconType, tool, key }) => {
          const isActive = active === tool;
          const isLocked = isActive && locked;
          return (
            <button
              key={tool}
              title={
                isLocked ? `${label} (${key}) · locked — Esc to release` : `${label} (${key})`
              }
              aria-pressed={isActive}
              data-tool={tool}
              data-locked={isLocked ? "true" : "false"}
              // Shift-click locks the tool (FR-003a).
              onClick={(event) => setTool(tool, { lock: event.shiftKey })}
              className={`relative grid h-[30px] w-8 place-items-center rounded-sm border ${
                isActive
                  ? "border-accent bg-accent-900 text-accent-200"
                  : "border-transparent text-neutral-300 hover:bg-neutral-800"
              }`}
            >
              <IconType size={16} />
              {isLocked && (
                <span
                  data-testid="lock-dot"
                  className="absolute right-[3px] bottom-[3px] h-[6px] w-[6px] rounded-full bg-accent-300"
                />
              )}
            </button>
          );
        })}
        <button
          type="button"
          data-testid="new-drawing"
          title="New drawing (Drawing())"
          aria-label="New drawing"
          onClick={openNewDrawing}
          className="grid h-[30px] w-8 place-items-center rounded-sm border border-transparent text-neutral-300 hover:bg-neutral-800"
        >
          <PaintBrushIcon size={16} />
        </button>
        <ComponentMenu />
        <span className="mx-1 my-[6px] w-px bg-neutral-800" aria-hidden="true" />
        <LayoutButtons />
        {/* A fixed slot, so the tools do not move when the chip comes and goes. */}
        <div className="ml-1 flex w-[140px] shrink-0">
          <ToolStyleChip />
        </div>
      </div>
      <div className="flex min-w-[256px] items-center justify-end gap-2">
        <ProblemsButton />
        {/* Feature 012: project.toml and prologue.py open in the editor, one button each. */}
        <button
          type="button"
          data-testid="project-settings"
          title="Project settings (project.toml)"
          aria-label="Project settings"
          onClick={() => openProjectFile("settings")}
          className="grid h-[28px] w-8 place-items-center rounded-sm text-neutral-300 hover:bg-neutral-800"
        >
          <GearSixIcon size={14} />
        </button>
        <PrologueButton />
        <button
          type="button"
          data-testid="edit-styles"
          title="Styles (project.styles)"
          aria-label="Styles"
          aria-pressed={stylesOpen}
          onClick={toggleStyles}
          className="grid h-[28px] w-8 place-items-center rounded-sm text-neutral-300 hover:bg-neutral-800 aria-pressed:bg-accent-900 aria-pressed:text-accent-200"
        >
          <PaletteIcon size={14} />
        </button>
        <button
          type="button"
          data-testid="commands"
          onClick={() => useEditor.setState({ paletteOpen: true })}
          className="flex h-[28px] items-center gap-2 rounded-[8px] border border-divider px-2 text-neutral-300 hover:bg-neutral-800"
        >
          <MagnifyingGlassIcon size={14} />
          Commands
          <span className="font-mono text-[10.5px] text-neutral-500">Ctrl K</span>
        </button>
        <PresentButton />
      </div>
    </header>
  );
}
