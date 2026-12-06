import {
  ArrowLineLeftIcon,
  ArrowLineRightIcon,
  ArrowsOutLineHorizontalIcon,
  HourglassMediumIcon,
  PlayIcon,
  ScissorsIcon,
  StopIcon,
} from "@phosphor-icons/react";
import { FRAMES_PER_SECOND, formatSeconds } from "./snapping";
import { type PointerEvent, useEffect, useRef, useState } from "react";
import { send } from "../connection/client";
import { useEditor } from "../connection/store";
import { IdleTail } from "./IdleTail";
import { LABEL_WIDTH, TRACK_END_MARGIN, Tracks } from "./Tracks";
import { type TimelineView, fit, follow, pan, rulerStep, zoom } from "./timelineView";

const RECORDING = "oklch(0.72 0.14 25)";
const HINT = "oklch(0.82 0.11 80)";
/** The time the playhead can move in: slightly lighter than the labels' column. */
const TIME_RANGE = "color-mix(in srgb, var(--color-neutral-100) 5%, transparent)";
/** The playhead's line starts at its moment, so the tint reaches this far past the last one. */
const PLAYHEAD_WIDTH = 1.5;
/** The time after the segment's end: darkened and hatched. */
const AFTER_END = {
  backgroundColor: "rgb(0 0 0 / 0.55)",
  backgroundImage:
    "repeating-linear-gradient(135deg, transparent 0 5px, color-mix(in srgb, var(--color-neutral-500) 22%, transparent) 5px 7px)",
};

function TransportButton({
  label,
  title,
  onClick,
  accent,
  disabled,
  children,
}: {
  label: string;
  title?: string;
  onClick: () => void;
  accent?: boolean;
  disabled?: boolean;
  children: React.ReactNode;
}) {
  return (
    <button
      type="button"
      aria-label={label}
      title={title ?? label}
      disabled={disabled}
      onClick={onClick}
      className={`grid h-[24px] min-w-[26px] shrink-0 place-items-center rounded-[4px] border px-1 font-mono text-[10.5px] whitespace-nowrap ${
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

/** The Wait and Remove time controls (feature 013, US6): an amount, then two buttons. */
function TimeControls() {
  const amount = useEditor((s) => s.timeAmount);
  const ms = Math.round((Number.isFinite(amount) ? amount : 0) * 1000);
  const iconButton =
    "grid h-[24px] w-[24px] place-items-center rounded-[4px] text-neutral-300 hover:bg-neutral-800 disabled:opacity-40";
  return (
    <div className="mr-1 flex items-center gap-1">
      <label className="flex h-[24px] items-center rounded-[4px] border border-divider pr-[5px] font-mono text-[11px] text-neutral-200">
        <input
          aria-label="Time to insert or remove, in seconds"
          data-testid="time-amount"
          type="number"
          min={0.1}
          step={0.1}
          value={amount}
          onChange={(event) => useEditor.setState({ timeAmount: Number(event.target.value) })}
          onKeyDown={(event) => event.stopPropagation()}
          className="w-[38px] bg-transparent pl-[5px] text-right outline-none [appearance:textfield] [&::-webkit-inner-spin-button]:appearance-none"
        />
        s
      </label>
      <button
        type="button"
        aria-label="Wait"
        title="Wait (insert time at the playhead)"
        disabled={ms <= 0}
        onClick={() => send({ type: "insert_time", ms })}
        className={iconButton}
      >
        <HourglassMediumIcon size={14} />
      </button>
      <button
        type="button"
        aria-label="Remove time"
        title="Remove time from the playhead"
        disabled={ms <= 0}
        onClick={() => send({ type: "remove_time", ms })}
        className={iconButton}
      >
        <ScissorsIcon size={14} />
      </button>
    </div>
  );
}

/** The current segment's duration in seconds; typing a new one retimes the segment (feature 034). */
function DurationField({ index, duration }: { index: number; duration: number }) {
  const [draft, setDraft] = useState<string | null>(null);
  const cancelled = useRef(false);
  const shown = String(Number(formatSeconds(duration)));
  // A different segment, or a new length, replaces whatever was being typed.
  useEffect(() => setDraft(null), [index, duration]);
  const commit = () => {
    const value = Number(draft);
    setDraft(null);
    if (cancelled.current) {
      cancelled.current = false;
      return;
    }
    if (draft === null || draft.trim() === "" || !Number.isFinite(value)) return;
    const ms = Math.round(value * 1000);
    if (ms !== Math.round(duration)) send({ type: "set_segment_duration", index, ms });
  };
  return (
    <label className="mr-1 flex h-[24px] items-center gap-1 rounded-[4px] border border-divider pr-[5px] pl-[5px] font-mono text-[11px] text-neutral-400">
      Duration
      <input
        aria-label="Segment duration, in seconds"
        data-testid="segment-duration"
        type="number"
        min={0}
        step={0.1}
        value={draft ?? shown}
        onChange={(event) => setDraft(event.target.value)}
        onFocus={(event) => event.target.select()}
        onBlur={commit}
        onKeyDown={(event) => {
          event.stopPropagation();
          if (event.key === "Enter") event.currentTarget.blur();
          if (event.key === "Escape") {
            cancelled.current = true;
            event.currentTarget.blur();
          }
        }}
        className="w-[44px] bg-transparent text-right text-neutral-200 outline-none [appearance:textfield] [&::-webkit-inner-spin-button]:appearance-none"
      />
      s
    </label>
  );
}

/** The playhead's frame and seconds. On its own, so only it draws again on every frame. */
function Readout({ duration }: { duration: number }) {
  const ms = useEditor((s) => s.geometry?.ms ?? 0);
  return (
    <>
      <span data-testid="timeline-readout" className="ml-2 font-mono text-[11px] whitespace-nowrap text-neutral-200 @max-[500px]:hidden">
        f {pad(frameOf(ms))} / {pad(frameOf(duration))}
      </span>
      <span data-testid="timeline-seconds" className="font-mono text-[11px] whitespace-nowrap text-neutral-500 @max-[560px]:hidden">
        {formatSeconds(ms)}s
      </span>
    </>
  );
}

/** The playhead line. On its own, so only it draws again on every frame. */
function Playhead({
  view,
  length,
  color,
  record,
}: {
  view: TimelineView;
  length: number;
  color: string;
  record: boolean;
}) {
  const ms = useEditor((s) => s.geometry?.ms ?? 0);
  return (
    <div
      data-testid="playhead"
      data-recording={record || undefined}
      className="absolute top-0 bottom-0"
      style={{
        width: PLAYHEAD_WIDTH,
        left: `${((ms - view.fromMs) / length) * 100}%`,
        background: color,
        display: ms < view.fromMs - 1 || ms > view.toMs + 1 ? "none" : undefined,
      }}
    >
      <div className="absolute top-0 left-[-4px] h-[9px] w-[9px]" style={{ background: color }} />
    </div>
  );
}

export function TimelinePanel() {
  const segment = useEditor((s) => s.segments[s.currentSegment]);
  const current = useEditor((s) => s.currentSegment);
  const record = useEditor((s) => s.record);
  const hint = useEditor((s) => s.editHint);
  const playing = useEditor((s) => s.geometry?.playing ?? false);
  const preparing = useEditor((s) => s.geometry?.preparing ?? false);
  const ruler = useRef<HTMLDivElement>(null);
  const scroller = useRef<HTMLDivElement>(null);
  const scrubbing = useRef(false);

  const duration = segment?.duration_ms ?? 0;
  const [view, setView] = useState<TimelineView>(() => fit(duration));
  // A new segment, or a fitted view whose segment changed length, fits again (FR-016).
  const segmentId = segment?.id;
  useEffect(() => {
    setView(fit(duration));
  }, [segmentId]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => {
    setView((current) => (current.fitted ? fit(duration) : pan(current, 0, duration)));
  }, [duration]);
  // While playing, a zoomed view pages to follow the playhead (FR-017).
  useEffect(
    () =>
      useEditor.subscribe((s) => {
        if (s.geometry?.playing) setView((current) => follow(current, s.geometry?.ms ?? 0, duration));
      }),
    [duration],
  );

  // Ctrl+wheel zooms about the pointer; a horizontal or Shift+wheel pans (research R-12).
  useEffect(() => {
    const element = scroller.current;
    if (!element) return;
    const onWheel = (event: WheelEvent) => {
      const box = ruler.current?.getBoundingClientRect();
      if (!box) return;
      if (event.ctrlKey) {
        event.preventDefault();
        setView((current) => {
          const fraction = Math.min(1, Math.max(0, (event.clientX - box.left) / box.width));
          const anchor = current.fromMs + fraction * (current.toMs - current.fromMs);
          return zoom(current, anchor, event.deltaY < 0 ? 1.25 : 0.8, duration);
        });
      } else if (event.shiftKey || Math.abs(event.deltaX) > Math.abs(event.deltaY)) {
        event.preventDefault();
        const delta = event.shiftKey && event.deltaX === 0 ? event.deltaY : event.deltaX;
        setView((current) => pan(current, (delta / box.width) * (current.toMs - current.fromMs), duration));
      }
    };
    element.addEventListener("wheel", onWheel, { passive: false });
    return () => element.removeEventListener("wheel", onWheel);
  }, [duration]);

  // The ruler's width, measured on resize rather than read on every (playback) render.
  const [rulerWidth, setRulerWidth] = useState(600);
  useEffect(() => {
    const element = ruler.current;
    if (!element) return;
    const observer = new ResizeObserver(() => setRulerWidth(element.clientWidth));
    observer.observe(element);
    setRulerWidth(element.clientWidth);
    return () => observer.disconnect();
  }, []);

  const length = view.toMs - view.fromMs;
  const playheadColor = record ? RECORDING : "var(--color-neutral-400)";
  const percent = (t: number) => ((t - view.fromMs) / length) * 100;
  const endsBeforeRight = segment !== undefined && duration < view.toMs;
  // No time at all: the end is at frame 0, and a note stands in for the time labels.
  const singleFrame = segment !== undefined && duration === 0;

  const seekTo = (event: PointerEvent<HTMLDivElement>) => {
    if (!segment || !ruler.current) return;
    const box = ruler.current.getBoundingClientRect();
    const fraction = Math.min(1, Math.max(0, (event.clientX - box.left) / box.width));
    send({ type: "seek", segment: segment.id, ms: Math.round(view.fromMs + fraction * length) });
  };

  const step = rulerStep(view, Math.max(1, rulerWidth));
  const ticks: number[] = [];
  for (let t = Math.ceil(view.fromMs / step) * step; t <= view.toMs + 0.5; t += step) ticks.push(t);
  const tickLabel = (t: number) =>
    step >= 500 ? `${Number((t / 1000).toFixed(1))}s` : `f${Math.round((t * FRAMES_PER_SECOND) / 1000)}`;
  return (
    <section
      data-panel="Timeline"
      data-docs-region="timeline"
      className="flex min-h-0 flex-1 flex-col bg-surface"
      onPointerDownCapture={() => useEditor.getState().setFocusArea("timeline")}
    >
      <header className="@container flex h-[36px] shrink-0 items-center gap-2 px-[10px]">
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
          <span
            data-testid="edit-hint"
            title={hint}
            className="line-clamp-2 min-w-0 text-[11.5px] leading-tight"
            style={{ color: HINT }}
          >
            {hint}
          </span>
        )}
        <div className="ml-auto flex shrink-0 items-center gap-1">
          <TimeControls />
          <DurationField index={current} duration={duration} />
          <button
            type="button"
            aria-label="Fit segment"
            title="Fit segment"
            data-fitted={view.fitted || undefined}
            onClick={() => setView(fit(duration))}
            className={`mr-1 grid h-[24px] w-[24px] place-items-center rounded-[4px] hover:bg-neutral-800 ${
              view.fitted ? "text-neutral-400" : "text-accent-200"
            }`}
          >
            <ArrowsOutLineHorizontalIcon size={14} />
          </button>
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
            label={preparing ? "Preparing…" : playing ? "Stop" : "Play"}
            title={
              preparing
                ? "Running your Python functions once, so playback needs no Python"
                : "Play the segment (Space). Next and Back are the Right and Left arrows"
            }
            disabled={preparing}
            onClick={() => send({ type: "play" })}
          >
            {preparing ? "Preparing…" : playing ? <StopIcon size={13} /> : <PlayIcon size={13} />}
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
          <Readout duration={duration} />
        </div>
      </header>
      <div ref={scroller} className="min-h-0 flex-1 overflow-x-hidden overflow-y-auto">
        {/* As tall as the rows, so the end shade and the playhead reach the scrolled ones too. */}
        <div className="relative min-h-full">
          {/* Where the playhead can move: from the view's start to the segment's end. */}
          {duration > view.fromMs && (
            <div
              data-testid="time-range"
              className="pointer-events-none absolute top-0 bottom-0"
              style={{
                background: TIME_RANGE,
                left: LABEL_WIDTH,
                ...(endsBeforeRight
                  ? { width: `calc((100% - ${LABEL_WIDTH + TRACK_END_MARGIN}px) * ${percent(duration) / 100})` }
                  : { right: TRACK_END_MARGIN - PLAYHEAD_WIDTH }),
              }}
            />
          )}
          {/* The segment's end: the time after it shaded, a thick line and a filled "end" tag (design
              addendum). Drawn before the ruler and the rows, so their labels and keys stay on top. The
              tag is left of the line, clear of the playhead's head and of the tick label at the end. */}
          {endsBeforeRight && (
            <div
              data-testid="after-end"
              className="pointer-events-none absolute top-0 right-0 bottom-0"
              style={{
                ...AFTER_END,
                left: `calc(${LABEL_WIDTH}px + (100% - ${LABEL_WIDTH + TRACK_END_MARGIN}px) * ${Math.max(0, percent(duration) / 100)})`,
              }}
            />
          )}
          {endsBeforeRight && duration >= view.fromMs && (
            <div
              className="pointer-events-none absolute top-0 bottom-0"
              style={{ left: LABEL_WIDTH, right: TRACK_END_MARGIN }}
            >
              <div
                data-testid="segment-end"
                data-ms={duration}
                className="absolute top-0 bottom-0 w-[3px] bg-warning"
                style={{ left: `${percent(duration)}%` }}
              >
                <span className="absolute top-[2px] right-full mr-[5px] rounded-[3px] bg-warning px-[4px] font-mono text-[10px] leading-[14px] font-medium text-bg">
                  end
                </span>
              </div>
            </div>
          )}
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
              {singleFrame ? (
                <span
                  data-testid="single-frame"
                  className="absolute top-0 left-[10px] text-[10.5px] whitespace-nowrap text-neutral-300"
                >
                  Single frame · Wait adds time
                </span>
              ) : (
                ticks.map((t) => (
                  <span
                    key={t}
                    data-after-end={(endsBeforeRight && t > duration) || undefined}
                    className="absolute top-0 data-after-end:text-neutral-700"
                    style={{ left: `${percent(t)}%` }}
                  >
                    {tickLabel(t)}
                  </span>
                ))
              )}
            </div>
          </div>
          <Tracks fromMs={view.fromMs} toMs={view.toMs} />
          {segment && <IdleTail segment={segment} index={current} view={view} />}
          <div
            className="pointer-events-none absolute top-0 bottom-0"
            style={{ left: LABEL_WIDTH, right: TRACK_END_MARGIN }}
          >
            <Playhead view={view} length={length} color={playheadColor} record={record} />
          </div>
        </div>
      </div>
    </section>
  );
}
