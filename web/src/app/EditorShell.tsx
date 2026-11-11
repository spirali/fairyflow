import { FrameView } from "../canvas/FrameView";
import { ConsolePanel } from "../console/ConsolePanel";
import { useEditor } from "../connection/store";
import { ElementTree } from "../elements/ElementTree";
import { PropertiesPanel } from "../properties/PropertiesPanel";
import { SceneList } from "../scenes/SceneList";
import { SegmentStrip } from "../timeline/SegmentStrip";
import { TimelinePanel } from "../timeline/TimelinePanel";
import { ElementNotice } from "./ElementNotice";
import { NewDrawingDialog } from "./NewDrawingDialog";
import { ProgramQuestionPopover } from "./ProgramQuestion";
import { Toasts } from "./Toasts";
import { ToolBar } from "./ToolBar";
import { useShortcuts } from "./useShortcuts";

export function SessionReplaced() {
  return (
    <main className="grid h-screen place-items-center bg-bg text-neutral-300">
      This project was opened in another window.
    </main>
  );
}

export function EditorShell() {
  useShortcuts();
  const replaced = useEditor((s) => s.sessionReplaced);
  if (replaced) return <SessionReplaced />;

  return (
    <div
      className="grid h-screen w-screen overflow-hidden bg-bg text-[12.5px]"
      style={{
        gridTemplateColumns: "280px minmax(0,1fr) 280px",
        gridTemplateRows: "44px minmax(0,1fr) 300px",
      }}
    >
      <ToolBar />
      <aside className="row-span-2 flex min-h-0 flex-col border-r border-neutral-800 bg-surface">
        <SceneList />
        <ElementTree />
      </aside>
      <FrameView />
      <PropertiesPanel />
      <div
        className="col-span-2 grid min-h-0 border-t border-neutral-800"
        style={{ gridTemplateColumns: "1fr 1.55fr" }}
      >
        <ConsolePanel />
        <div className="flex min-h-0 min-w-0 flex-col border-l border-neutral-800">
          <SegmentStrip />
          <TimelinePanel />
        </div>
      </div>
      <Toasts />
      <ElementNotice />
      <ProgramQuestionPopover />
      <NewDrawingDialog />
    </div>
  );
}
