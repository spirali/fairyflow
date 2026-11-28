import { CaretDownIcon, GlobeIcon, MonitorPlayIcon, PlayIcon } from "@phosphor-icons/react";
import { DropdownMenu } from "radix-ui";
import { useState } from "react";
import { secret, send } from "../connection/client";

const STORAGE_KEY = "fairyflow-present-in";

type Target = "browser" | "player";

/** Opens (or reuses) the present window and moves it to the playhead's segment (feature 013, R-18). */
function presentInBrowser(): void {
  const key = secret();
  if (!key) return;
  // Opened in the click itself, as browsers block pop-ups opened later. The name reuses an open one.
  // The address is new every time, so a reused window loads the page afresh and reads the key:
  // with the same address only the `#secret` part would differ, which browsers treat as a jump
  // within the page, and a window left without a connection would stay blank.
  window.open(`/?view=present&open=${Date.now()}#secret=${key}`, "fairyflow-present");
  send({ type: "present", from: "segment" });
}

const OPTIONS: { target: Target; menu: string; label: string; title: string; icon: typeof PlayIcon; run: () => void }[] = [
  {
    target: "browser",
    menu: "Browser, from current segment",
    label: "Present",
    title: "Present in the browser from current segment",
    icon: GlobeIcon,
    run: presentInBrowser,
  },
  {
    target: "player",
    menu: "Native player, from current segment",
    label: "Present in player",
    title: "Present in the native player from current segment",
    icon: MonitorPlayIcon,
    run: () => send({ type: "present_native" }),
  },
];

function remembered(): Target {
  try {
    if (sessionStorage.getItem(STORAGE_KEY) === "player") return "player";
  } catch {
    // Without storage the default is used.
  }
  return "browser";
}

/** The Present split button: the menu chooses where to present, and the main part does it. */
export function PresentButton() {
  const [target, setTarget] = useState<Target>(remembered);
  const current = OPTIONS.find((o) => o.target === target) ?? OPTIONS[0];
  const choose = (next: Target) => {
    setTarget(next);
    try {
      sessionStorage.setItem(STORAGE_KEY, next);
    } catch {
      // Remembered for this page only.
    }
  };
  return (
    <div className="flex h-[28px] items-stretch" data-testid="present-button">
      <button
        type="button"
        title={current.title}
        onClick={current.run}
        className="btn btn-primary h-[28px] rounded-r-none py-0 pr-[10px] pl-[12px] text-[12.5px]"
      >
        <PlayIcon size={14} />
        {current.label}
      </button>
      <DropdownMenu.Root>
        {/* `p-0!`: the unlayered `.btn` padding beats plain utilities and would squeeze out the icon. */}
        <DropdownMenu.Trigger
          aria-label="Present options"
          className="btn btn-primary h-[28px] w-[22px] rounded-l-none border-l-accent-700 p-0!"
        >
          <CaretDownIcon size={12} />
        </DropdownMenu.Trigger>
        <DropdownMenu.Portal>
          <DropdownMenu.Content
            align="end"
            sideOffset={4}
            className="z-40 whitespace-nowrap rounded-lg bg-surface p-1 text-[12.5px]"
            style={{ boxShadow: "var(--shadow-lg)" }}
          >
            <DropdownMenu.RadioGroup value={target} onValueChange={(value) => choose(value as Target)}>
              {OPTIONS.map(({ target: option, menu, icon: Icon }) => (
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
