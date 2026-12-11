import {
  CaretLeftIcon,
  CaretRightIcon,
  PlusIcon,
  SkipBackIcon,
  SkipForwardIcon,
} from "@phosphor-icons/react";
import { ContextMenu } from "radix-ui";
import { type KeyboardEvent, useEffect, useRef, useState } from "react";
import { InlineRename } from "../app/InlineRename";
import { useElementSize } from "../app/useElementSize";
import { send } from "../connection/client";
import type { SegmentRow } from "../connection/generated/SegmentRow";
import { useEditor } from "../connection/store";
import { RemoveIdleItem } from "./IdleTail";
import { StripLifetime } from "./StripLifetime";
import { THUMB_GAP, THUMB_WIDTH } from "./lifetimeGeometry";

function StripButton({
  label,
  onClick,
  children,
}: {
  label: string;
  onClick: () => void;
  children: React.ReactNode;
}) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      onClick={onClick}
      className="grid h-[22px] w-[22px] shrink-0 place-items-center rounded-[4px] border border-divider text-neutral-300 hover:bg-neutral-800"
    >
      {children}
    </button>
  );
}

function MenuItem({ label, onSelect }: { label: string; onSelect: () => void }) {
  return (
    <ContextMenu.Item
      onSelect={onSelect}
      className="cursor-default rounded-sm px-2 py-1 text-neutral-200 outline-none data-[highlighted]:bg-neutral-800"
    >
      {label}
    </ContextMenu.Item>
  );
}

function Thumbnail({ segment, index }: { segment: SegmentRow; index: number }) {
  const current = useEditor((s) => s.currentSegment === index);
  const image = useEditor((s) => s.thumbnails[segment.id]);
  const isLast = useEditor((s) => index === s.segments.length - 1);
  const idle = segment.idle_from_ms !== null;
  const [renaming, setRenaming] = useState(false);
  const renameError = useEditor((s) =>
    s.renameError?.target === "cue" && s.renameError.id === segment.id ? s.renameError : null,
  );
  // A refused name goes back into the field, to be corrected there.
  useEffect(() => {
    if (renameError) setRenaming(true);
  }, [renameError]);
  const thumbnail = (
    <button
      type="button"
      data-segment={index}
      data-current={current || undefined}
      aria-label={`Segment ${index + 1}`}
      onClick={() => send({ type: "go_segment", index })}
      className={`relative h-[48px] w-[72px] shrink-0 overflow-hidden rounded-[4px] bg-neutral-900 ${
        current ? "border-2 border-accent" : "border border-neutral-700"
      }`}
    >
      {image && (
        <img
          alt=""
          src={`data:image/png;base64,${image}`}
          className="absolute inset-0 h-full w-full object-cover"
        />
      )}
      <span
        data-segment-label
        className={`absolute bottom-[1px] left-[3px] font-mono text-[9.5px] ${
          current ? "text-accent-200" : "text-neutral-400"
        }`}
      >
        {index + 1}
        {segment.cue ? ` ${segment.cue}` : ""}
      </span>
    </button>
  );
  if (renaming) {
    return (
      <div className="h-[48px] w-[72px] shrink-0">
        <InlineRename
          value={renameError?.name ?? segment.cue ?? ""}
          error={renameError?.message}
          onCommit={(name) => {
            setRenaming(false);
            useEditor.setState({
              renameError: null,
              pendingRename: { target: "cue", id: segment.id, name },
            });
            send({ type: "rename_cue", segment: segment.id, name: name || null });
          }}
          onCancel={() => {
            setRenaming(false);
            useEditor.setState({ renameError: null });
          }}
        />
      </div>
    );
  }
  if (isLast && !idle) return thumbnail;
  return (
    <ContextMenu.Root>
      <ContextMenu.Trigger asChild>{thumbnail}</ContextMenu.Trigger>
      <ContextMenu.Portal>
        <ContextMenu.Content
          className="z-40 rounded-lg bg-surface p-1 text-[12.5px]"
          style={{ boxShadow: "var(--shadow-lg)" }}
        >
          {!isLast && (
            <>
              <MenuItem label="Rename cue" onSelect={() => setRenaming(true)} />
              <MenuItem
                label="Delete cue"
                onSelect={() => send({ type: "delete_cue", segment: segment.id })}
              />
            </>
          )}
          {idle && <RemoveIdleItem index={index} />}
        </ContextMenu.Content>
      </ContextMenu.Portal>
    </ContextMenu.Root>
  );
}

function JumpBox({ close }: { close: () => void }) {
  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    event.stopPropagation();
    if (event.key === "Escape") close();
    if (event.key !== "Enter") return;
    const { segments } = useEditor.getState();
    const text = event.currentTarget.value.trim();
    const number = Number(text);
    const index =
      text !== "" && Number.isInteger(number)
        ? number - 1
        : segments.findIndex((s) => s.cue === text);
    if (index >= 0 && index < segments.length) send({ type: "go_segment", index });
    close();
  };
  return (
    <input
      autoFocus
      aria-label="Go to segment"
      placeholder="Number or cue"
      onKeyDown={onKeyDown}
      onBlur={close}
      className="absolute top-full right-0 z-30 mt-1 w-[130px] rounded-lg border border-accent bg-bg px-2 py-1 text-[12px] text-neutral-100 outline-none"
    />
  );
}

export function SegmentStrip() {
  const segments = useEditor((s) => s.segments);
  const current = useEditor((s) => s.currentSegment);
  const area = useRef<HTMLDivElement>(null);
  const { width } = useElementSize(area);
  const [jumping, setJumping] = useState(false);

  // Set while a drag of the lifetime bar scrolls the window.
  const [override, setOverride] = useState<number | null>(null);

  // The window keeps the current segment centred and clamps at the ends.
  const fits = Math.max(1, Math.floor((width + THUMB_GAP) / (THUMB_WIDTH + THUMB_GAP)));
  const centred = Math.max(
    0,
    Math.min(current - Math.floor(fits / 2), Math.max(0, segments.length - fits)),
  );
  const start = override ?? centred;
  const go = (index: number) => {
    if (index >= 0 && index < segments.length) send({ type: "go_segment", index });
  };

  return (
    <section
      data-panel="Segments"
      data-docs-region="strip"
      className="flex h-[66px] shrink-0 items-center gap-[6px] border-b border-neutral-800 bg-surface px-[10px] py-[8px]"
    >
      {/* Buttons stack in pairs, no taller than a preview: First and Last on top, Previous and
          Next below them (feature 015, FR-037). */}
      <div data-testid="strip-controls" className="flex shrink-0 flex-col gap-[4px]">
        <StripButton label="First segment" onClick={() => go(0)}>
          <SkipBackIcon size={12} />
        </StripButton>
        <StripButton label="Previous segment" onClick={() => go(current - 1)}>
          <CaretLeftIcon size={12} />
        </StripButton>
      </div>
      <div ref={area} className="relative min-w-0 flex-1">
        <div className="flex gap-[6px] overflow-hidden">
          {segments.slice(start, start + fits).map((segment, offset) => (
            <Thumbnail key={segment.id} segment={segment} index={start + offset} />
          ))}
        </div>
        <StripLifetime
          windowStart={start}
          fits={fits}
          areaRef={area}
          onWindowStart={setOverride}
        />
      </div>
      <div data-testid="strip-controls" className="flex shrink-0 flex-col gap-[4px]">
        <StripButton label="Last segment" onClick={() => go(segments.length - 1)}>
          <SkipForwardIcon size={12} />
        </StripButton>
        <StripButton label="Next segment" onClick={() => go(current + 1)}>
          <CaretRightIcon size={12} />
        </StripButton>
      </div>
      <div data-testid="strip-controls" className="relative flex shrink-0 flex-col items-start gap-[4px]">
        <StripButton label="Add cue at playhead" onClick={() => send({ type: "add_cue" })}>
          <PlusIcon size={12} />
        </StripButton>
        {jumping && <JumpBox close={() => setJumping(false)} />}
        <button
          type="button"
          data-testid="segment-counter"
          onClick={() => setJumping((open) => !open)}
          className="h-[22px] rounded-lg border border-divider px-2 font-mono text-[11px] whitespace-nowrap text-neutral-300"
        >
          {current + 1} / {segments.length} ▾
        </button>
      </div>
    </section>
  );
}
