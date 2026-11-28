import { memo } from "react";
import type { Overlay } from "../connection/generated/Overlay";
import type { TreeRow } from "../connection/generated/TreeRow";
import { useEditor } from "../connection/store";

/** The kind ("row" or "column") of the element `id` in the tree. */
function kindOf(tree: TreeRow[], id: string): string {
  for (const row of tree) {
    if (row.id === id) return row.kind;
    const inside = kindOf(row.children, id);
    if (inside) return inside;
  }
  return "";
}

/**
 * A dashed box for each empty row and column, so that it can be seen and clicked (feature 018).
 * Editor only: the present window does not mount the selection overlay.
 */
function PlaceholderOverlayView({
  overlay,
  width,
  height,
}: {
  overlay: Overlay;
  width: number;
  height: number;
}) {
  const tree = useEditor((s) => s.tree);
  return (
    <>
      {overlay.placeholders.map((box) => (
        <div
          key={box.id}
          data-testid="run-placeholder"
          data-run={box.id}
          className="pointer-events-none absolute flex items-center justify-center rounded-[4px] border border-dashed border-accent-700 font-mono text-[10.5px] text-accent-200"
          style={{
            left: `${(box.x / width) * 100}%`,
            top: `${(box.y / height) * 100}%`,
            width: `${(box.w / width) * 100}%`,
            height: `${(box.h / height) * 100}%`,
          }}
        >
          {kindOf(tree, box.id)}
        </div>
      ))}
    </>
  );
}

/** Drawn again only when its props change: the overlay is resent with every frame. */
export const PlaceholderOverlay = memo(PlaceholderOverlayView);
