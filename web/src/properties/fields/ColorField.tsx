import { CaretDownIcon } from "@phosphor-icons/react";
import { DropdownMenu, Popover } from "radix-ui";
import { useState } from "react";
import type { Change } from "../../connection/generated/Change";
import type { EditValue } from "../../connection/generated/EditValue";
import { useEditor } from "../../connection/store";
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
  commitMember,
  toValue = (color) => color,
}: {
  targets: string[];
  /** The test name; also the member set, unless `commitMember` is given. */
  member: string;
  value: string | null;
  state?: string;
  editable?: boolean;
  /** The member a chosen color changes, such as `fill` for a gradient's stop. */
  commitMember?: string;
  /** The value sent for a chosen color (for example the whole gradient with one stop changed). */
  toValue?: (color: string) => EditValue;
}) {
  const display = value ?? "";
  const target = commitMember ?? member;
  const { state, dispatch, text, commit, onKeyDown } = useTextCommit(
    targets,
    (typed) => ({ type: "set", member: target, value: toValue(typed.trim()) }),
    display,
  );
  const gesture = useGesture(targets, target, (request) => dispatch({ type: "commit", request }));
  const [picked, setPicked] = useState<string | null>(null);
  const palette = useEditor((s) => s.palette);
  // A project color's name shows its current value in the swatch (feature 015, FR-022).
  const named = palette.find((entry) => entry.name === (picked ?? value));
  const shown = named?.color ?? picked ?? (value || "#000000");
  const { hex, alpha } = splitColor(shown);
  const choose = (name: string) =>
    dispatch({ type: "commit", request: panelEdit(targets, { type: "set", member: target, value: toValue(name) }) });
  const pick = (next: string) => {
    setPicked(next);
    gesture.update(toValue(next));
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
              <PickerText targets={targets} member={member} value={shown} commit={(typed) => ({ type: "set", member: target, value: toValue(typed) })} />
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
        {palette.length > 0 && editable && (
          <PaletteMenu member={member} palette={palette} current={value} onChoose={choose} />
        )}
      </div>
      <FieldNote error={state.error} hint={null} />
    </div>
  );
}

/** The project colors, to pick one by name in two clicks (feature 015, FR-019, SC-005). */
function PaletteMenu({
  member,
  palette,
  current,
  onChoose,
}: {
  member: string;
  palette: { name: string; color: string }[];
  current: string | null;
  onChoose: (name: string) => void;
}) {
  return (
    <DropdownMenu.Root>
      <DropdownMenu.Trigger
        data-testid={`palette-${member}`}
        aria-label={`${member} project colors`}
        className="grid h-[20px] w-[16px] shrink-0 place-items-center rounded-sm text-neutral-400 hover:bg-neutral-800"
      >
        <CaretDownIcon size={11} />
      </DropdownMenu.Trigger>
      <DropdownMenu.Portal>
        <DropdownMenu.Content
          align="end"
          className="z-50 max-h-[260px] overflow-y-auto rounded-lg bg-surface p-1 text-[12px]"
          style={{ boxShadow: "var(--shadow-lg)" }}
        >
          {palette.map((entry) => (
            <DropdownMenu.Item
              key={entry.name}
              data-testid={`palette-entry-${entry.name}`}
              onSelect={() => onChoose(entry.name)}
              className="flex cursor-default items-center gap-2 rounded-sm px-2 py-1 text-neutral-200 outline-none data-[highlighted]:bg-neutral-800"
            >
              <span
                className="h-[12px] w-[12px] shrink-0 rounded-[3px] border border-divider"
                style={{ background: entry.color }}
              />
              <span className="font-mono">{entry.name}</span>
              {entry.name === current && <span className="ml-auto text-accent-300">•</span>}
            </DropdownMenu.Item>
          ))}
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu.Root>
  );
}

function PickerText({
  targets,
  member,
  value,
  commit,
}: {
  targets: string[];
  member: string;
  value: string;
  commit: (text: string) => Change;
}) {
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
              request: panelEdit(targets, commit(text.trim())),
            });
            setText(null);
          }
        }}
      />
      <FieldNote error={state.error} hint={null} />
    </>
  );
}
