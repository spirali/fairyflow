import { XIcon } from "@phosphor-icons/react";
import { useEffect, useRef } from "react";
import { send } from "../connection/client";
import { useEditor } from "../connection/store";
import { StylesView } from "./StylesView";

const close = () => useEditor.setState({ stylesOpen: false });

/** Opens the Styles window, or closes it. Editor state, so it has no console command. */
export function toggleStyles(): void {
  const { stylesOpen, markup } = useEditor.getState();
  // A text being edited is committed first, so a change of a style does not run under it.
  if (!stylesOpen && markup && !markup.pending) send({ type: "editor_commit" });
  useEditor.setState({ stylesOpen: !stylesOpen });
}

function Window() {
  const window = useRef<HTMLDivElement>(null);
  // The keyboard moves here, so Escape closes the window at once.
  useEffect(() => window.current?.focus(), []);
  return (
    <div
      ref={window}
      role="dialog"
      aria-labelledby="styles-title"
      tabIndex={-1}
      data-testid="styles-window"
      className="fixed top-[50px] right-2 z-40 flex max-h-[calc(100vh-60px)] w-[560px] max-w-[calc(100vw-16px)] flex-col gap-3 rounded-[14px] border border-divider bg-surface p-[14px] text-[12px] text-neutral-300 outline-none"
      style={{ boxShadow: "var(--shadow-lg)" }}
      onKeyDown={(event) => {
        // A field takes Escape for itself, and so does an open menu.
        if (event.key !== "Escape" || event.defaultPrevented || event.target instanceof HTMLInputElement) return;
        event.preventDefault();
        event.stopPropagation();
        close();
      }}
    >
      <header className="flex items-center gap-2">
        <h2 id="styles-title" className="m-0 text-[13px] font-medium text-neutral-100">
          Styles
        </h2>
        <button type="button" aria-label="Close" onClick={close} className="ml-auto text-neutral-400">
          <XIcon size={14} />
        </button>
      </header>
      <StylesView />
    </div>
  );
}

/**
 * The project's styles in a window of their own (feature 028). It leaves the canvas and the rest of
 * the editor usable, so a change shows as it is made.
 */
export function StylesWindow() {
  const open = useEditor((s) => s.stylesOpen);
  return open ? <Window /> : null;
}
