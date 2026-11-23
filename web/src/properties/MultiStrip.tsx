import {
  AlignBottomIcon,
  AlignCenterHorizontalIcon,
  AlignCenterVerticalIcon,
  AlignLeftIcon,
  AlignRightIcon,
  AlignTopIcon,
  ArrowsInIcon,
  ColumnsIcon,
  GridFourIcon,
  RowsIcon,
  StackIcon,
} from "@phosphor-icons/react";
import { canArrange, canStagger, openGrid, openStagger } from "../canvas/popovers";
import { useEditor } from "../connection/store";
import { Tooltip } from "radix-ui";
import { type ReactNode, useState } from "react";
import type { MultiView } from "../connection/generated/MultiView";
import { panelEdit } from "./usePanelEdit";

const ALIGNS = [
  { action: "left", label: "align left", Icon: AlignLeftIcon },
  { action: "center", label: "align center", Icon: AlignCenterHorizontalIcon },
  { action: "right", label: "align right", Icon: AlignRightIcon },
  { action: "top", label: "align top", Icon: AlignTopIcon },
  { action: "middle", label: "align middle", Icon: AlignCenterVerticalIcon },
  { action: "bottom", label: "align bottom", Icon: AlignBottomIcon },
];

function StripButton({
  action,
  label,
  reason,
  onClick,
  children,
}: {
  action: string;
  label: string;
  reason: string | null;
  onClick: () => void;
  children: ReactNode;
}) {
  const button = (
    <button
      type="button"
      data-testid={`strip-${action}`}
      aria-label={label}
      aria-disabled={reason !== null}
      aria-description={reason ?? undefined}
      data-reason={reason ?? undefined}
      onClick={() => reason === null && onClick()}
      className={`grid h-[24px] w-[24px] place-items-center rounded-sm border border-divider ${
        reason === null ? "text-neutral-200 hover:bg-neutral-800" : "cursor-not-allowed text-neutral-600"
      }`}
    >
      {children}
    </button>
  );
  return (
    <Tooltip.Root delayDuration={200}>
      <Tooltip.Trigger asChild>{button}</Tooltip.Trigger>
      <Tooltip.Portal>
        <Tooltip.Content
          side="bottom"
          data-testid={`strip-${action}-tooltip`}
          className="z-50 rounded-md bg-surface px-2 py-1 text-[11.5px] text-neutral-200"
          style={{ boxShadow: "var(--shadow-md)" }}
        >
          {reason ?? label}
        </Tooltip.Content>
      </Tooltip.Portal>
    </Tooltip.Root>
  );
}

/** The align and distribute strip of design 10d (FR-020, FR-021, clarification 2). */
export function MultiStrip({ view, readOnly }: { view: MultiView; readOnly: boolean }) {
  const [gap, setGap] = useState("");
  const [keep, setKeep] = useState(true);
  const strip = view.strip;
  const blocked = readOnly ? "not while playing" : null;
  const reason = (r: string | null) => blocked ?? r;
  const send = (action: string, extra: { gap?: number | null; keep?: boolean | null } = {}) =>
    panelEdit(view.ids, { type: "strip", action, gap: extra.gap ?? null, keep: extra.keep ?? null });
  const gapValue = gap.trim() === "" ? null : Number(gap);
  // Arranging depends on the tree only, so that is all this subscribes to (FR-009a).
  useEditor((s) => s.tree);
  const arranged = canArrange(useEditor.getState(), view.ids);
  const arrangeReason = arranged === true ? null : arranged;
  const staggered = canStagger(view.ids);
  const staggerReason = staggered === true ? null : staggered;
  return (
    <Tooltip.Provider>
      <section data-testid="multi-strip" className="flex flex-col gap-2 border-b border-divider pb-3">
        <div className="flex flex-wrap gap-1">
          {ALIGNS.map(({ action, label, Icon }) => (
            <StripButton key={action} action={action} label={label} reason={reason(strip.align)} onClick={() => send(action)}>
              <Icon size={14} />
            </StripButton>
          ))}
        </div>
        <div className="flex items-center gap-1">
          <StripButton
            action="distribute_h"
            label="distribute horizontally"
            reason={reason(strip.distribute)}
            onClick={() => send("distribute_h", { gap: gapValue })}
          >
            <ColumnsIcon size={14} />
          </StripButton>
          <StripButton
            action="distribute_v"
            label="distribute vertically"
            reason={reason(strip.distribute)}
            onClick={() => send("distribute_v", { gap: gapValue })}
          >
            <RowsIcon size={14} />
          </StripButton>
          <input
            data-testid="strip-gap"
            aria-label="gap"
            placeholder="gap"
            inputMode="decimal"
            value={gap}
            onChange={(event) => setGap(event.target.value)}
            className="h-[24px] w-[56px] rounded-sm border border-divider bg-bg px-[6px] text-[12px] text-neutral-100 outline-none focus:border-accent"
          />
        </div>
        <div className="flex items-center gap-2">
          <StripButton
            action="center_on_slide"
            label="center on slide"
            reason={reason(strip.center)}
            onClick={() => send("center_on_slide", { keep })}
          >
            <ArrowsInIcon size={14} />
          </StripButton>
          <span className="text-[12px] text-neutral-300">center on slide</span>
          <label className="ml-auto flex items-center gap-1 text-[11.5px] text-neutral-400">
            <input
              type="checkbox"
              data-testid="strip-keep"
              checked={keep}
              onChange={(event) => setKeep(event.target.checked)}
              className="accent-accent"
            />
            keep as relation
          </label>
        </div>
        <div className="flex items-center gap-1">
          <StripButton
            action="grid"
            label="Arrange in grid…"
            reason={reason(arrangeReason)}
            onClick={() => openGrid(view.ids, document.querySelector("[data-testid=strip-grid]"))}
          >
            <GridFourIcon size={14} />
          </StripButton>
          <StripButton
            action="stagger"
            label="Stagger births…"
            reason={reason(staggerReason)}
            onClick={() =>
              openStagger(view.ids, document.querySelector("[data-testid=strip-stagger]"))
            }
          >
            <StackIcon size={14} />
          </StripButton>
          <span className="text-[12px] text-neutral-300">grid · stagger</span>
        </div>
      </section>
    </Tooltip.Provider>
  );
}
