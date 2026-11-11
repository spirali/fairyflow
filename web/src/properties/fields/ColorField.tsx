import { Popover } from "radix-ui";
import { useState } from "react";
import { panelEdit, useField, useGesture } from "../usePanelEdit";
import { FieldNote, INPUT, inputBorder, useTextCommit } from "./Field";

/** `#rrggbb` and an opacity from 0 to 1, from `#rrggbb` or `#rrggbbaa`. */
export function splitColor(color: string): { hex: string; alpha: number } {
  const match = /^#([0-9a-fA-F]{6})([0-9a-fA-F]{2})?$/.exec(color.trim());
  if (!match) return { hex: "#000000", alpha: 1 };
  return { hex: `#${match[1].toLowerCase()}`, alpha: match[2] ? parseInt(match[2], 16) / 255 : 1 };
}

export function joinColor(hex: string, alpha: number): string {
  if (alpha >= 1) return hex;
  const byte = Math.round(Math.max(0, Math.min(1, alpha)) * 255)
    .toString(16)
    .padStart(2, "0");
  return `${hex}${byte}`;
}

/**
 * A color: a swatch and its text. The swatch opens a picker with opacity whose dragging
 * previews live and commits when it closes (FR-006, design addendum).
 */
export function ColorField({
  targets,
  member,
  value,
  state: rowState,
  editable = true,
}: {
  targets: string[];
  member: string;
  value: string | null;
  state?: string;
  editable?: boolean;
}) {
  const display = value ?? "";
  const { state, dispatch, text, commit, onKeyDown } = useTextCommit(
    targets,
    (typed) => ({ type: "set", member, value: typed.trim() }),
    display,
  );
  const gesture = useGesture(targets, member, (request) => dispatch({ type: "commit", request }));
  const [picked, setPicked] = useState<string | null>(null);
  const shown = picked ?? (value || "#000000");
  const { hex, alpha } = splitColor(shown);
  const pick = (next: string) => {
    setPicked(next);
    gesture.update(next);
  };
  return (
    <div className="flex min-w-0 flex-col gap-[2px]">
      <div className="flex min-w-0 items-center gap-[6px]">
        <Popover.Root
          onOpenChange={(open) => {
            if (!open) {
              gesture.end();
              setPicked(null);
            }
          }}
        >
          <Popover.Trigger asChild disabled={!editable}>
            <button
              type="button"
              data-testid={`swatch-${member}`}
              aria-label={`${member} color`}
              className="h-[14px] w-[14px] shrink-0 rounded-[3px] border border-divider"
              style={{ background: shown }}
            />
          </Popover.Trigger>
          <Popover.Portal>
            <Popover.Content
              side="left"
              align="start"
              sideOffset={8}
              data-testid="color-picker"
              className="z-50 flex w-[220px] flex-col gap-2 rounded-[10px] bg-surface p-[10px]"
              style={{ boxShadow: "var(--shadow-md)" }}
            >
              <input
                type="color"
                aria-label="color"
                value={hex}
                onChange={(event) => pick(joinColor(event.target.value, alpha))}
                className="h-[120px] w-[200px] cursor-pointer rounded-sm border border-divider bg-bg"
              />
              <label className="flex items-center gap-2 text-[11px] text-neutral-400">
                opacity
                <input
                  type="range"
                  min={0}
                  max={100}
                  value={Math.round(alpha * 100)}
                  onChange={(event) => pick(joinColor(hex, Number(event.target.value) / 100))}
                  className="flex-1 accent-accent"
                />
                <span className="w-[32px] text-right font-mono">{Math.round(alpha * 100)}%</span>
              </label>
              <PickerText targets={targets} member={member} value={shown} />
            </Popover.Content>
          </Popover.Portal>
        </Popover.Root>
        <input
          data-testid={`field-${member}`}
          aria-label={member}
          readOnly={!editable}
          value={text}
          className={`${INPUT} ${inputBorder(state.error, rowState)} font-mono text-[11px]`}
          onChange={(event) => dispatch({ type: "type", text: event.target.value })}
          onBlur={commit}
          onKeyDown={onKeyDown}
        />
      </div>
      <FieldNote error={state.error} hint={null} />
    </div>
  );
}

function PickerText({ targets, member, value }: { targets: string[]; member: string; value: string }) {
  const [state, dispatch] = useField();
  const [text, setText] = useState<string | null>(null);
  return (
    <>
      <input
        aria-label={`${member} text`}
        value={text ?? value}
        className={`${INPUT} ${inputBorder(state.error)} font-mono text-[11px]`}
        onChange={(event) => setText(event.target.value)}
        onKeyDown={(event) => {
          if (event.key === "Enter" && text !== null) {
            dispatch({
              type: "commit",
              request: panelEdit(targets, { type: "set", member, value: text.trim() }),
            });
            setText(null);
          }
        }}
      />
      <FieldNote error={state.error} hint={null} />
    </>
  );
}
