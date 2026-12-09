import { send } from "../connection/client";
import type { PanelTab } from "../connection/generated/PanelTab";
import { useEditor } from "../connection/store";

const LABELS: Record<PanelTab, string> = {
  text: "Text",
  parameters: "Parameters",
  position: "Position",
  style: "Style",
  layout: "Layout",
  variables: "Variables",
  image: "Image",
  lifetime: "Lifetime",
  camera: "Camera",
};

/**
 * The tab to show for a selection with `tabs` (FR-013): the open tab when the selection has it,
 * otherwise the first tab. Texts and components list Text and Parameters first, so one click on
 * one shows its source or parameters unless the open tab also applies to it (FR-012).
 */
export function pickTab(open: PanelTab | null, tabs: readonly PanelTab[]): PanelTab | null {
  if (tabs.length === 0) return null;
  if (open && tabs.includes(open)) return open;
  return tabs[0];
}

/** The tab strip under the panel header (design addendum "Properties panel tabs"). */
export function PanelTabs({
  tabs,
  open,
  slide = false,
}: {
  tabs: readonly PanelTab[];
  open: PanelTab | null;
  /** The tabs of the selected slide, whose open tab is remembered apart (feature 036). */
  slide?: boolean;
}) {
  return (
    <div
      role="tablist"
      data-testid="panel-tabs"
      className="flex h-[28px] shrink-0 items-stretch gap-3 border-b border-divider"
    >
      {tabs.map((tab) => {
        const selected = tab === open;
        return (
          <button
            key={tab}
            type="button"
            role="tab"
            aria-selected={selected}
            data-tab={tab}
            onClick={() => {
              // Leaving the Text tab ends its editing session as one undo step (research R-12).
              const markup = useEditor.getState().markup;
              if (open === "text" && tab !== "text" && markup && !markup.pending) {
                send({ type: "editor_commit" });
              }
              useEditor.setState(slide ? { slidePanelTab: tab } : { panelTab: tab });
            }}
            className={`-mb-px border-b-2 px-0 text-[11.5px] ${
              selected
                ? "border-accent-500 text-neutral-100"
                : "border-transparent text-neutral-400 hover:text-neutral-200"
            }`}
          >
            {LABELS[tab]}
          </button>
        );
      })}
    </div>
  );
}
