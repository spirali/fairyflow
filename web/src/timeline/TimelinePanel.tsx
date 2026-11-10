import { ArrowLineLeftIcon, ArrowLineRightIcon, PlayIcon, StopIcon } from "@phosphor-icons/react";
import { type PointerEvent, useRef } from "react";
import { send } from "../connection/client";
import { useEditor } from "../connection/store";
import { TRACK_END_MARGIN, Tracks } from "./Tracks";

const FRAMES_PER_SECOND = 30;
const RECORDING = "oklch(0.72 0.14 25)";
const HINT = "oklch(0.82 0.11 80)";
/** A segment with no animation still needs a ruler to show. */
const SHORTEST_RULER_MS = 1000;
const LABEL_WIDTH = 150;

function TransportButton({
  label,
  title,
  onClick,
  accent,
  children,
}: {
  label: string;
  title?: string;
  onClick: () => void;
  accent?: boolean;
  children: React.ReactNode;
}) {
  return (
    <button
      type="button"
      aria-label={label}
      title={title ?? label}
      onClick={onClick}
      className={`grid h-[24px] min-w-[26px] place-items-center rounded-[4px] border px-1 font-mono text-[10.5px] ${
        accent ? "border-accent-700 text-accent-200" : "border-divider text-neutral-300"
      } hover:bg-neutral-800`}
    >
      {children}
    </button>
  );
}

function frameOf(ms: number): number {
  return Math.round((ms * FRAMES_PER_SECOND) / 1000);
}

function pad(frame: number): string {
  return String(frame).padStart(3, "0");
}

export function TimelinePanel() {
  const segment = useEditor((s) => s.segments[s.currentSegment]);
  const current = useEditor((s) => s.currentSegment);
  const record = useEditor((s) => s.record);
  const hint = useEditor((s) => s.editHint);
  const ms = useEditor((s) => s.geometry?.ms ?? 0);
  const playing = useEditor((s) => s.geometry?.playing ?? false);
  const ruler = useRef<HTMLDivElement>(null);
  const scrubbing = useRef(false);

  const duration = segment?.duration_ms ?? 0;
  const length = Math.max(duration, SHORTEST_RULER_MS);
  const playheadColor = record ? RECORDING : "var(--color-neutral-400)";

  const seekTo = (event: PointerEvent<HTMLDivElement>) => {
    if (!segment || !ruler.current) return;
    const box = ruler.current.getBoundingClientRect();
    const fraction = Math.min(1, Math.max(0, (event.clientX - box.left) / box.width));
    send({ type: "seek", segment: segment.id, ms: Math.round(fraction * length) });
  };

  const seconds = Math.ceil(length / 1000);
  return (
    <section data-panel="Timeline" data-docs-region="timeline" className="flex min-h-0 flex-1 flex-col bg-surface">
      <header className="flex h-[36px] shrink-0 items-center gap-2 px-[10px]">
        <span className="font-medium text-neutral-100">Timeline</span>
        <span data-testid="timeline-segment" className="text-neutral-500">
          · seg {current + 1}
        </span>
        <button
          type="button"
          data-testid="record"
          aria-pressed={record}
          onClick={() => send({ type: "set_record", on: !record })}
          className="ml-2 flex h-[24px] items-center gap-[5px] rounded-[12px] border px-[9px] text-[11.5px]"
          style={
            record
              ? { color: RECORDING, borderColor: RECORDING }
              : { color: "var(--color-neutral-400)", borderColor: "var(--color-divider)" }
          }
        >
          {record && <span className="h-[6px] w-[6px] rounded-full" style={{ background: RECORDING }} />}
          Rec
        </button>
        {hint && (
          <span data-testid="edit-hint" className="min-w-0 truncate text-[11.5px]" style={{ color: HINT }}>
            {hint}
          </span>
        )}
        <div className="ml-auto flex items-center gap-1">
          <TransportButton label="Segment start" onClick={() => send({ type: "go_edge", end: false })}>
            <ArrowLineLeftIcon size={13} />
          </TransportButton>
          <TransportButton label="Previous keyframe" onClick={() => send({ type: "go_key", forward: false })}>
            ◆‹
          </TransportButton>
          <TransportButton accent label="Back one frame" onClick={() => send({ type: "step_frames", count: -1 })}>
            ‹ 1f
          </TransportButton>
          <TransportButton
            label={playing ? "Stop" : "Play"}
            title="Play the segment (Space). Next and Back are the Right and Left arrows"
            onClick={() => send({ type: "play" })}
          >
            {playing ? <StopIcon size={13} /> : <PlayIcon size={13} />}
          </TransportButton>
          <TransportButton accent label="Forward one frame" onClick={() => send({ type: "step_frames", count: 1 })}>
            1f ›
          </TransportButton>
          <TransportButton label="Next keyframe" onClick={() => send({ type: "go_key", forward: true })}>
            ›◆
          </TransportButton>
          <TransportButton label="Segment end" onClick={() => send({ type: "go_edge", end: true })}>
            <ArrowLineRightIcon size={13} />
          </TransportButton>
          <span data-testid="timeline-readout" className="ml-2 font-mono text-[11px] text-neutral-200">
            f {pad(frameOf(ms))} / {pad(frameOf(duration))}
          </span>
          <span data-testid="timeline-seconds" className="font-mono text-[11px] text-neutral-500">
            {(ms / 1000).toFixed(2)}s
          </span>
        </div>
      </header>
      <div className="relative min-h-0 flex-1 overflow-x-hidden overflow-y-auto">
        <div
          className="grid h-[18px]"
          style={{
            gridTemplateColumns: `${LABEL_WIDTH}px minmax(0,1fr)`,
            paddingRight: TRACK_END_MARGIN,
          }}
        >
          <span />
          <div
            ref={ruler}
            data-testid="timeline-ruler"
            className="relative cursor-ew-resize font-mono text-[9.5px] text-neutral-500 select-none"
            onPointerDown={(event) => {
              event.currentTarget.setPointerCapture(event.pointerId);
              scrubbing.current = true;
              seekTo(event);
            }}
            onPointerMove={(event) => {
              if (scrubbing.current) seekTo(event);
            }}
            onPointerUp={() => {
              scrubbing.current = false;
            }}
          >
            {Array.from({ length: seconds + 1 }, (_, second) => (
              <span
                key={second}
                className="absolute top-0"
                style={{ left: `${((second * 1000) / length) * 100}%` }}
              >
                {second}s
              </span>
            ))}
          </div>
        </div>
        <Tracks length={length} />
        <div
          className="pointer-events-none absolute top-0 bottom-0"
          style={{ left: LABEL_WIDTH, right: TRACK_END_MARGIN }}
        >
          <div
            data-testid="playhead"
            data-recording={record || undefined}
            className="absolute top-0 bottom-0 w-[1.5px]"
            style={{ left: `${(ms / length) * 100}%`, background: playheadColor }}
          >
            <div className="absolute top-0 left-[-4px] h-[9px] w-[9px]" style={{ background: playheadColor }} />
          </div>
        </div>
      </div>
    </section>
  );
}
