import {
  ArrowUpRightIcon,
  CircleIcon,
  CodeIcon,
  CursorIcon,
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
import { send } from "../connection/client";
import type { Tool } from "../connection/generated/Tool";
import { useEditor } from "../connection/store";
import { openNewDrawing } from "./NewDrawingDialog";
import { ProblemsButton } from "./ProblemsButton";

const UNAVAILABLE = "Not available yet";

const TOOLS: { label: string; icon: Icon; tool?: Tool }[] = [
  { label: "Select (V)", icon: CursorIcon, tool: "select" },
  { label: "Rectangle (R)", icon: RectangleIcon, tool: "rect" },
  { label: "Ellipse", icon: CircleIcon },
  { label: "Line", icon: LineSegmentIcon },
  { label: "Arrow (A)", icon: ArrowUpRightIcon, tool: "arrow" },
  { label: "Path (P)", icon: PenNibIcon, tool: "pen" },
  { label: "Text", icon: TextTIcon },
  { label: "Code", icon: CodeIcon },
  { label: "Image", icon: ImageIcon },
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
        {TOOLS.map(({ label, icon: IconType, tool }) =>
          tool ? (
            <button
              key={label}
              title={label}
              aria-pressed={active === tool}
              data-tool={tool}
              onClick={() => setTool(tool)}
              className={`grid h-[30px] w-8 place-items-center rounded-sm border ${
                active === tool
                  ? "border-accent bg-accent-900 text-accent-200"
                  : "border-transparent text-neutral-300 hover:bg-neutral-800"
              }`}
            >
              <IconType size={16} />
            </button>
          ) : (
            <button
              key={label}
              aria-disabled
              title={UNAVAILABLE}
              className="grid h-[30px] w-8 cursor-not-allowed place-items-center rounded-sm border border-transparent text-neutral-600"
            >
              <IconType size={16} />
            </button>
          ),
        )}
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
        <button
          type="button"
          data-testid="project-settings"
          title="Project settings (opens project.toml)"
          aria-label="Project settings"
          onClick={() => send({ type: "open_project_settings" })}
          className="grid h-[28px] w-8 place-items-center rounded-sm text-neutral-300 hover:bg-neutral-800"
        >
          <GearSixIcon size={14} />
        </button>
        <UnavailableButton icon={MagnifyingGlassIcon} text="Commands" />
        <UnavailableButton icon={PlayIcon} text="Present" />
      </div>
    </header>
  );
}
