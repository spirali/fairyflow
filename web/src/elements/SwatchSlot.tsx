import { WarningIcon } from "@phosphor-icons/react";
import type { Swatch } from "../connection/generated/Swatch";
import { useEditor } from "../connection/store";
import { cssGradient } from "../properties/fields/gradient";
import { fileName } from "./fileStatusText";
import { DANGER } from "./FileStatus";
import { swatchText } from "./swatchText";

const OUTLINE = "1px solid var(--color-neutral-600)";

/** An image file as the server drew it, or that it cannot be shown. */
function FileThumbnail({ file }: { file: string }) {
  const png = useEditor((s) => s.imageThumbs[file]);
  const problem = useEditor((s) => s.files[file]?.problem ?? null);
  // Not drawn yet.
  if (png === undefined) return null;
  if (png === null) {
    return (
      <span
        data-file-problem
        title={problem ?? `${fileName(file)} cannot be shown.`}
        className="grid place-items-center"
        style={{ color: DANGER }}
      >
        <WarningIcon size={12} />
      </span>
    );
  }
  return (
    <img
      data-testid="swatch"
      data-thumbnail="true"
      src={`data:image/png;base64,${png}`}
      className="h-3 w-3 object-contain"
      alt=""
    />
  );
}

/** The colors of an element or a style as a small square. */
export function SwatchSquare({ swatch }: { swatch: Swatch }) {
  const shape = swatch.type === "shape";
  const fill = shape ? swatch.fill : swatch.color;
  const stroke = shape ? (swatch.stroke?.color ?? null) : null;
  const dashed = shape && (swatch.stroke?.dash.length ?? 0) > 0;
  return (
    <span
      data-testid="swatch"
      data-swatch-fill={fill ?? ""}
      data-swatch-stroke={stroke ?? ""}
      data-swatch-dashed={dashed || undefined}
      title={swatchText(swatch)}
      className="h-3 w-3 rounded-[2px]"
      style={{
        background: shape && swatch.gradient ? cssGradient(swatch.gradient.stops, swatch.gradient.angle) : (fill ?? "transparent"),
        // The border shows the stroke's color, and only whether it is dashed: its width and
        // pattern would not fit the square.
        border: stroke ? `1.5px ${dashed ? "dashed" : "solid"} ${stroke}` : OUTLINE,
      }}
    />
  );
}

/**
 * The fixed slot between a tree row's icon and name (feature 026): the element's colors at the
 * playhead, as the server resolved them, or an image's thumbnail. Empty for containers, so names
 * stay aligned.
 */
export function SwatchSlot({ id, file }: { id: string; file: string | null }) {
  const swatch = useEditor((s) => s.swatches[id]);
  const square = swatch ? <SwatchSquare swatch={swatch} /> : null;
  return (
    <span className="grid h-[16px] w-[16px] shrink-0 place-items-center">
      {file === null ? square : <FileThumbnail file={file} />}
    </span>
  );
}
