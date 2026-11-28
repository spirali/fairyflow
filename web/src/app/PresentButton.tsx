import { CaretDownIcon, FilmStripIcon, PlayIcon, SkipBackIcon } from "@phosphor-icons/react";
import { DropdownMenu } from "radix-ui";
import { useState } from "react";
import { secret, send } from "../connection/client";
import type { PresentStart } from "../connection/generated/PresentStart";

const STORAGE_KEY = "fairyflow-present-from";

const OPTIONS: { from: PresentStart; menu: string; label: string; title: string; icon: typeof PlayIcon }[] = [
  { from: "segment", menu: "Start from current segment", label: "Present", title: "Present from current segment", icon: PlayIcon },
  { from: "scene", menu: "Start from current scene", label: "Present scene", title: "Present from current scene", icon: FilmStripIcon },
  { from: "beginning", menu: "Start from the beginning", label: "Present all", title: "Present from the beginning", icon: SkipBackIcon },
];

function remembered(): PresentStart {
  try {
    const value = sessionStorage.getItem(STORAGE_KEY);
    if (value === "segment" || value === "scene" || value === "beginning") return value;
  } catch {
    // Without storage the default is used.
  }
  return "segment";
}

/** Opens (or reuses) the present window and moves it to the chosen start (feature 013, R-18). */
export function present(from: PresentStart): void {
  const key = secret();
  if (!key) return;
  // Opened in the click itself, as browsers block pop-ups opened later. The name reuses an open one.
  // The address is new every time, so a reused window loads the page afresh and reads the key:
  // with the same address only the `#secret` part would differ, which browsers treat as a jump
  // within the page, and a window left without a connection would stay blank.
  window.open(`/?view=present&open=${Date.now()}#secret=${key}`, "fairyflow-present");
  send({ type: "present", from });
}

/** The Present split button: the main part repeats the last start used (design addendum). */
export function PresentButton() {
  const [from, setFrom] = useState<PresentStart>(remembered);
  const current = OPTIONS.find((o) => o.from === from) ?? OPTIONS[0];
  const choose = (next: PresentStart) => {
    setFrom(next);
    try {
      sessionStorage.setItem(STORAGE_KEY, next);
    } catch {
      // Remembered for this page only.
    }
    present(next);
  };
  return (
    <div className="flex h-[28px] items-stretch" data-testid="present-button">
      <button
        type="button"
        title={current.title}
        onClick={() => present(from)}
        className="btn btn-primary h-[28px] rounded-r-none py-0 pr-[10px] pl-[12px] text-[12.5px]"
      >
        <PlayIcon size={14} />
        {current.label}
      </button>
      <DropdownMenu.Root>
        <DropdownMenu.Trigger
          aria-label="Present options"
          className="btn btn-primary h-[28px] w-[22px] rounded-l-none border-l-accent-700 p-0"
        >
          <CaretDownIcon size={12} />
        </DropdownMenu.Trigger>
        <DropdownMenu.Portal>
          <DropdownMenu.Content
            align="end"
            sideOffset={4}
            className="z-40 w-[220px] rounded-lg bg-surface p-1 text-[12.5px]"
            style={{ boxShadow: "var(--shadow-lg)" }}
          >
            <DropdownMenu.RadioGroup value={from} onValueChange={(value) => choose(value as PresentStart)}>
              {OPTIONS.map(({ from: option, menu, icon: Icon }) => (
                <DropdownMenu.RadioItem
                  key={option}
                  value={option}
                  className="flex h-[28px] cursor-default items-center gap-2 rounded-sm px-2 text-neutral-200 outline-none data-[highlighted]:bg-neutral-800"
                >
                  <Icon size={14} className="text-neutral-400" />
                  <span className="flex-1">{menu}</span>
                  <DropdownMenu.ItemIndicator className="text-accent-300">✓</DropdownMenu.ItemIndicator>
                </DropdownMenu.RadioItem>
              ))}
            </DropdownMenu.RadioGroup>
          </DropdownMenu.Content>
        </DropdownMenu.Portal>
      </DropdownMenu.Root>
    </div>
  );
}
