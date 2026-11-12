import { useEditor } from "../connection/store";
import { GroupSection } from "./GroupSection";
import { ImageProperties, useSelectedImage } from "./ImageProperties";
import { LifetimeSection } from "./LifetimeSection";
import { MarkupEditor } from "./MarkupEditor";
import { MultiStrip } from "./MultiStrip";
import { PanelHeader } from "./PanelHeader";
import { PlacementInParent } from "./PlacementInParent";
import { PropertyGrid } from "./PropertyGrid";

function kindsText(kinds: { kind: string; count: number }[]): string {
  return kinds.map((k) => `${k.count} ${k.kind}`).join(", ");
}

/**
 * The properties panel in column 3 (feature 009): what the server projects for the selection.
 * The markup editor and the image file status stay below the grid (FR-026).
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
  return (
    <section
      data-testid="properties-panel"
      data-docs-region="properties"
      data-busy={panel?.busy || undefined}
      className="flex min-h-0 min-w-0 flex-col gap-3 overflow-y-auto border-l border-neutral-800 bg-surface p-3"
    >
      {pending ? (
        <MarkupEditor embedded />
      ) : multi ? (
        <>
          <MultiStrip view={multi} readOnly={readOnly} />
          <header data-testid="panel-header" className="text-[12px] text-neutral-200">
            {multi.count} elements · <span className="text-neutral-500">{kindsText(multi.kinds)}</span>
          </header>
          <PropertyGrid targets={multi.ids} rows={multi.rows} readOnly={readOnly} />
        </>
      ) : single ? (
        <>
          <PanelHeader view={single} />
          {!single.alive && (
            <p data-testid="not-alive" className="m-0 text-[11.5px] text-warning">
              Not alive in this segment
            </p>
          )}
          <PropertyGrid
            key={single.id}
            targets={[single.id]}
            rows={single.rows}
            position={single.position}
            readOnly={readOnly}
          />
          {single.group && <GroupSection id={single.id} view={single.group} readOnly={readOnly} />}
          {single.child && <PlacementInParent id={single.id} view={single.child} readOnly={readOnly} />}
          <LifetimeSection id={single.id} view={single.lifetime} readOnly={readOnly} />
          {markupOpen ? <MarkupEditor embedded /> : image ? <ImageProperties row={image} embedded /> : null}
        </>
      ) : markupOpen ? (
        <MarkupEditor embedded />
      ) : (
        <p data-testid="panel-hint" className="m-0 text-[12px] text-neutral-500">
          Select an element to see its properties.
        </p>
      )}
    </section>
  );
}
