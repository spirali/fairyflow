import { useEffect, useRef } from "react";
import type { PanelTab } from "../connection/generated/PanelTab";
import type { PropertyRow } from "../connection/generated/PropertyRow";
import { useEditor } from "../connection/store";
import { GroupSection } from "./GroupSection";
import { VariablesSection } from "./VariablesSection";
import { ImageProperties, useSelectedImage } from "./ImageProperties";
import { LifetimeSection } from "./LifetimeSection";
import { MarkupEditor } from "./MarkupEditor";
import { MultiStrip } from "./MultiStrip";
import { PanelHeader } from "./PanelHeader";
import { PanelTabs, pickTab } from "./PanelTabs";
import { PlacementInParent } from "./PlacementInParent";
import { PropertyGrid } from "./PropertyGrid";

function kindsText(kinds: { kind: string; count: number }[]): string {
  return kinds.map((k) => `${k.count} ${k.kind}`).join(", ");
}

/** The open tab for the current selection, kept in the store across selections (FR-013). */
function useOpenTab(tabs: readonly PanelTab[]): PanelTab | null {
  const open = useEditor((s) => s.panelTab);
  const previous = useRef<readonly PanelTab[]>([]);
  const chosen = pickTab(open, previous.current, tabs);
  useEffect(() => {
    previous.current = tabs;
    if (chosen !== open) useEditor.setState({ panelTab: chosen });
  }, [tabs.join(","), chosen]);
  return chosen;
}

const rowsIn = (rows: PropertyRow[], tab: PanelTab) => rows.filter((row) => row.tab === tab);

/**
 * The Text tab: the element's source in the editor at once. Typing there starts the editing
 * session; keys typed anywhere else stay shortcuts (FR-012, research R-12).
 */
function TextTab({ id, kind, source }: { id: string; kind: string; source: string }) {
  return <MarkupEditor embedded element={{ id, kind, source }} />;
}

/**
 * The properties panel in column 3 (feature 009), in tabs (feature 012): what the server
 * projects for the selection.
 */
export function PropertiesPanel() {
  const panel = useEditor((s) => s.panel);
  const markupOpen = useEditor((s) => s.markup !== null);
  // A new element's editor stays put while the selection changes under it, so typing is
  // never cut off by a remount.
  const pending = useEditor((s) => s.markup?.pending ?? false);
  const image = useSelectedImage();
  const single = panel?.single ?? null;
  const multi = panel?.multi ?? null;
  const readOnly = panel?.read_only ?? false;
  const tabs = single?.tabs ?? multi?.tabs ?? [];
  const tab = useOpenTab(pending ? [] : tabs);
  return (
    <section
      data-testid="properties-panel"
      data-docs-region="properties"
      data-busy={panel?.busy || undefined}
      data-tab={tab ?? undefined}
      className="flex min-h-0 min-w-0 flex-1 flex-col gap-3 overflow-y-auto bg-surface p-3"
    >
      {pending ? (
        <MarkupEditor embedded />
      ) : multi ? (
        <>
          <MultiStrip view={multi} readOnly={readOnly} />
          <header data-testid="panel-header" className="text-[12px] text-neutral-200">
            {multi.count} elements · <span className="text-neutral-500">{kindsText(multi.kinds)}</span>
          </header>
          <PanelTabs tabs={multi.tabs} open={tab} />
          {tab && (
            <PropertyGrid targets={multi.ids} rows={rowsIn(multi.rows, tab)} readOnly={readOnly} />
          )}
        </>
      ) : single ? (
        <>
          <PanelHeader view={single} />
          {!single.alive && (
            <p data-testid="not-alive" className="m-0 text-[11.5px] text-warning">
              Not alive in this segment
            </p>
          )}
          <PanelTabs tabs={single.tabs} open={tab} />
          {tab === "text" && single.source !== null && (
            <TextTab id={single.id} kind={single.kind} source={single.source} />
          )}
          {(tab === "position" || tab === "style" || tab === "text") && (
            <PropertyGrid
              key={`${single.id}-${tab}`}
              targets={[single.id]}
              rows={rowsIn(single.rows, tab)}
              readOnly={readOnly}
            />
          )}
          {tab === "position" && single.child && (
            <PlacementInParent id={single.id} view={single.child} readOnly={readOnly} />
          )}
          {tab === "layout" && single.group && (
            <GroupSection id={single.id} view={single.group} readOnly={readOnly} />
          )}
          {tab === "variables" && (
            <VariablesSection id={single.id} variables={single.variables} readOnly={readOnly} />
          )}
          {tab === "image" && (
            <>
              <PropertyGrid
                key={`${single.id}-image`}
                targets={[single.id]}
                rows={rowsIn(single.rows, "image")}
                readOnly={readOnly}
              />
              {image && <ImageProperties row={image} embedded />}
            </>
          )}
          {tab === "lifetime" && (
            <LifetimeSection id={single.id} view={single.lifetime} readOnly={readOnly} />
          )}
        </>
      ) : markupOpen ? (
        <MarkupEditor embedded />
      ) : (
        <>
          <p data-testid="panel-hint" className="m-0 text-[12px] text-neutral-500">
            Select an element to see its properties.
          </p>
          <div data-testid="slide-variables" className="border-t border-divider pt-3">
            <VariablesSection
              id="slide"
              title="Slide variables"
              variables={panel?.slide_variables ?? []}
              readOnly={readOnly}
            />
          </div>
        </>
      )}
    </section>
  );
}
