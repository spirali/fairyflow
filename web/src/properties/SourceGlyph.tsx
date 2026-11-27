import { send } from "../connection/client";
import type { RowSource } from "../connection/generated/RowSource";

const LABELS: Record<RowSource, string> = {
  static: "",
  on_key: "on keyframe",
  interpolated: "between keyframes",
  bound: "set by expression",
  bound_error: "expression fails",
  mixed: "mixed",
  inherited: "from the style",
};

/**
 * The glyph in a row's leading column: where the value comes from (feature 019). A diamond is a
 * button that jumps to the next key; the other glyphs only tell.
 */
export function SourceGlyph({ source, id, member }: { source: RowSource; id: string | null; member: string }) {
  // An inherited value is told apart at its field, not by a glyph.
  if (source === "static" || source === "inherited") return <span />;
  const label = LABELS[source];
  if (source === "on_key" || source === "interpolated") {
    const diamond = (
      <span
        className={`block h-[7px] w-[7px] rotate-45 ${source === "on_key" ? "bg-accent" : "border-[1.5px] border-accent"}`}
      />
    );
    if (!id) return <span className="grid place-items-center" aria-label={label}>{diamond}</span>;
    return (
      <button
        type="button"
        data-testid={`glyph-${member}`}
        aria-label={`${label}: next keyframe`}
        title={label}
        className="grid h-[12px] w-[12px] place-items-center"
        onPointerDown={(event) => event.preventDefault()}
        onClick={() => send({ type: "go_property_key", id, member, forward: true })}
      >
        {diamond}
      </button>
    );
  }
  const look =
    source === "bound"
      ? "font-mono text-[11px] text-bound"
      : source === "bound_error"
        ? "font-mono text-[11px] text-danger"
        : "text-[11px] text-neutral-400";
  return (
    <span
      data-testid={`glyph-${member}`}
      aria-label={label}
      title={label}
      className={`grid h-[12px] w-[12px] place-items-center leading-none ${look}`}
    >
      {source === "mixed" ? "–" : "="}
    </span>
  );
}
