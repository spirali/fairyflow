import { ConfirmBreakDialog } from "../canvas/ConfirmBreakDialog";
import { FrameView } from "../canvas/FrameView";
import { Popovers } from "../canvas/Popovers";
import { ConsolePanel } from "../console/ConsolePanel";
import { Group, Panel, Separator, useDefaultLayout } from "react-resizable-panels";
import { useEditor } from "../connection/store";
import { ElementTree } from "../elements/ElementTree";
import { PropertiesPanel } from "../properties/PropertiesPanel";
import { StylesWindow } from "../properties/StylesWindow";
import { SceneList } from "../scenes/SceneList";
import { SegmentStrip } from "../timeline/SegmentStrip";
import { TimelinePanel } from "../timeline/TimelinePanel";
import { ElementNotice } from "./ElementNotice";
import { CommandPalette } from "./CommandPalette";
import { ConnectionLost, EditorKeyRefused } from "./ConnectionPages";
import { ImageDialog } from "./ImageDialog";
import { ProjectFileEditor } from "./ProjectFileEditor";
import { NewDrawingDialog } from "./NewDrawingDialog";
import { CopyDrawingsQuestion } from "./CopyDrawingsQuestion";
import { ProgramQuestionPopover } from "./ProgramQuestion";
import { registerActions } from "./registerActions";
import { Toasts } from "./Toasts";
import { ToolBar } from "./ToolBar";
import { useCtrlPick } from "./useCtrlPick";
import { useShortcuts } from "./useShortcuts";

registerActions();

export function SessionReplaced() {
  return (
    <main className="grid h-screen place-items-center bg-bg text-neutral-300">
      This project was opened in another window.
    </main>
  );
}

export function EditorShell() {
  useShortcuts();
  useCtrlPick();
  const replaced = useEditor((s) => s.sessionReplaced);
  const canUndo = useEditor((s) => s.canUndo);
  const connection = useEditor((s) => s.connection);
  if (replaced) return <SessionReplaced />;
  if (connection === "refused") return <EditorKeyRefused />;

  return (
    <div
      data-testid="editor"
      data-can-undo={canUndo ? "true" : "false"}
      className="grid h-screen w-screen overflow-hidden bg-bg text-[12.5px]"
      style={{ gridTemplateColumns: "minmax(0,1fr)", gridTemplateRows: "44px minmax(0,1fr)" }}
    >
      <ToolBar />
      <ResizableLayout />
      <Toasts />
      <ElementNotice />
      <ProgramQuestionPopover />
      <ConfirmBreakDialog />
      <CopyDrawingsQuestion />
      <NewDrawingDialog />
      <CommandPalette />
      <ImageDialog />
      <StylesWindow />
      <ProjectFileEditor />
      <Popovers />
      {connection === "lost" && <ConnectionLost />}
    </div>
  );
}

/** Panel sizes are kept per browser (FR-036); storage may be unavailable, so every access is guarded. */
const layoutStorage = {
  getItem(key: string): string | null {
    try {
      return window.localStorage.getItem(key);
    } catch {
      return null;
    }
  },
  setItem(key: string, value: string): void {
    try {
      window.localStorage.setItem(key, value);
    } catch {
      // Sizes are a convenience; without storage they reset on reload.
    }
  },
};

function useSavedLayout(id: string) {
  return useDefaultLayout({ id, storage: layoutStorage, onlySaveAfterUserInteractions: true });
}

/** A draggable edge between two panels; double-click restores the defaults (feature 015, US9). */
function Edge({ id, vertical = false }: { id: string; vertical?: boolean }) {
  return (
    <Separator
      id={id}
      data-testid={`edge-${id}`}
      className={`shrink-0 bg-neutral-800 transition-colors hover:bg-accent data-[separator=active]:bg-accent ${
        vertical ? "h-px" : "w-px"
      }`}
    />
  );
}

/**
 * The editor's panels, resized by dragging the edges between them (feature 015, FR-035). The
 * Scenes list and Elements tree share a vertical split too (feature 020).
 */
function ResizableLayout() {
  const main = useSavedLayout("fairyflow-main");
  const side = useSavedLayout("fairyflow-side");
  const center = useSavedLayout("fairyflow-center");
  const top = useSavedLayout("fairyflow-top");
  const bottom = useSavedLayout("fairyflow-bottom");
  return (
    <Group id="fairyflow-main" orientation="horizontal" className="min-h-0" {...main}>
      <Panel id="pane-side" defaultSize={279} minSize={180} maxSize={480} groupResizeBehavior="preserve-pixel-size">
        <aside className="flex h-full min-h-0 flex-col bg-surface">
          <Group id="fairyflow-side" orientation="vertical" {...side}>
            <Panel id="pane-scenes" defaultSize={210} minSize={96} groupResizeBehavior="preserve-pixel-size" className="grid min-h-0">
              <SceneList />
            </Panel>
            <Edge id="scenes" vertical />
            <Panel id="pane-elements" minSize={120} className="grid min-h-0">
              <ElementTree />
            </Panel>
          </Group>
        </aside>
      </Panel>
      <Edge id="side" />
      <Panel id="pane-center" minSize={400}>
        <Group id="fairyflow-center" orientation="vertical" {...center}>
          <Panel id="pane-top" minSize={200}>
            <Group id="fairyflow-top" orientation="horizontal" {...top}>
              <Panel id="pane-canvas" minSize={240}>
                <FrameView />
              </Panel>
              <Edge id="properties" />
              <Panel
                id="pane-properties"
                defaultSize={279}
                minSize={220}
                maxSize={520}
                groupResizeBehavior="preserve-pixel-size"
                className="grid min-h-0"
              >
                <PropertiesPanel />
              </Panel>
            </Group>
          </Panel>
          <Edge id="bottom" vertical />
          <Panel id="pane-bottom" defaultSize={300} minSize={160} maxSize="75%" groupResizeBehavior="preserve-pixel-size">
            <Group id="fairyflow-bottom" orientation="horizontal" {...bottom}>
              <Panel id="pane-console" defaultSize={`${100 / 2.55}`} minSize={220} className="grid min-h-0">
                <ConsolePanel />
              </Panel>
              <Edge id="timeline" />
              <Panel id="pane-timeline" minSize={320}>
                {/* The Segments strip keeps its compact height; only the timeline grows (FR-037). */}
                <div className="flex h-full min-h-0 min-w-0 flex-col">
                  <SegmentStrip />
                  <TimelinePanel />
                </div>
              </Panel>
            </Group>
          </Panel>
        </Group>
      </Panel>
    </Group>
  );
}
