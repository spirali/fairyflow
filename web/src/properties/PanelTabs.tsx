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
};

/** The tabs that hold what an element is made of: a text's source, a component's parameters. */
const CONTENT_TABS: readonly PanelTab[] = ["text", "parameters"];

/**
 * The tab to show for a selection with `tabs` (FR-012, FR-013): the open tab when the selection
 * has it, except that a selection that newly has a Text or Parameters tab opens on it, so one
 * click on a text shows its source and one click on a component its parameters; otherwise the
 * first tab.
 */
export function pickTab(
  open: PanelTab | null,
  previousTabs: readonly PanelTab[],
  tabs: readonly PanelTab[],
): PanelTab | null {
  if (tabs.length === 0) return null;
  for (const content of CONTENT_TABS) {
    if (tabs.includes(content) && !previousTabs.includes(content)) return content;
  }
  if (open && tabs.includes(open)) return open;
  return tabs[0];
}

/** The tab strip under the panel header (design addendum "Properties panel tabs"). */
export function PanelTabs({ tabs, open }: { tabs: readonly PanelTab[]; open: PanelTab | null }) {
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
              useEditor.setState({ panelTab: tab });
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
