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
  PenNibIcon,
  PlayIcon,
  RectangleIcon,
  TextTIcon,
} from "@phosphor-icons/react";
import type { Tool } from "../connection/generated/Tool";
import { useEditor } from "../connection/store";
import { openNewDrawing } from "./NewDrawingDialog";
import { openProjectFile } from "./ProjectFileEditor";
import { ProblemsButton } from "./ProblemsButton";

const UNAVAILABLE = "Not available yet";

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
  { label: "Image", icon: ImageIcon, tool: "image", key: "I", consoleName: "Image()" },
];

function UnavailableButton({ icon: IconType, text }: { icon: Icon; text: string }) {
  return (
    <button
      aria-disabled
      title={UNAVAILABLE}
      className="flex h-[28px] cursor-not-allowed items-center gap-1 rounded-sm px-2 text-neutral-600"
    >
      <IconType size={14} />
      {text}
    </button>
  );
}

export function ToolBar() {
  const active = useEditor((s) => s.tool);
  const locked = useEditor((s) => s.toolLocked);
  const setTool = useEditor((s) => s.setTool);
  const projectName = useEditor((s) => s.projectName);
  const sceneName = useEditor((s) => s.scenes.find((x) => x.id === s.currentScene)?.name ?? "");

  return (
    <header className="col-span-3 flex h-[44px] items-center gap-3 border-b border-neutral-800 bg-surface px-3">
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
        <button
          type="button"
          data-testid="edit-prologue"
          title="Prologue (prologue.py)"
          aria-label="Prologue"
          onClick={() => openProjectFile("prologue")}
          className="grid h-[28px] w-8 place-items-center rounded-sm text-neutral-300 hover:bg-neutral-800"
        >
          <FileCodeIcon size={14} />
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
        <UnavailableButton icon={PlayIcon} text="Present" />
      </div>
    </header>
  );
}
