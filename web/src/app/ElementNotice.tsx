import { Popover } from "radix-ui";
import { type RefObject, useEffect, useMemo, useState } from "react";
import { useEditor } from "../connection/store";

const MESSAGE_MS = 6000;

type Measurable = { getBoundingClientRect(): DOMRect };

/** Where a message about an element points: its outline on the canvas, or its tree row. */
function anchorFor(id: string, onCanvas: boolean): Measurable | null {
  const selector = onCanvas ? "[data-message-anchor]" : `[data-element-row="${CSS.escape(id)}"]`;
  return document.querySelector(selector);
}

/** A short message next to an element, closing on the next click or after a few seconds. */
export function ElementNotice() {
  const message = useEditor((s) => s.elementMessage);
  const [open, setOpen] = useState(false);

  useEffect(() => {
    if (!message) return;
    setOpen(true);
    const timer = setTimeout(() => setOpen(false), MESSAGE_MS);
    const close = () => setOpen(false);
    // The click that caused the message has already happened.
    window.addEventListener("pointerdown", close, { capture: true });
    return () => {
      clearTimeout(timer);
      window.removeEventListener("pointerdown", close, { capture: true });
    };
  }, [message]);

  const anchor = useMemo<RefObject<Measurable>>(
    () => ({
      current: {
        getBoundingClientRect: () =>
          (message && anchorFor(message.id, message.bounds !== null)?.getBoundingClientRect()) ??
          new DOMRect(),
      },
    }),
    [message],
  );

  if (!message) return null;
  return (
    <Popover.Root open={open}>
      <Popover.Anchor virtualRef={anchor} />
      <Popover.Portal>
        <Popover.Content
          key={message.key}
          side="bottom"
          align="start"
          sideOffset={6}
          role="alert"
          data-testid="element-message"
          onOpenAutoFocus={(event) => event.preventDefault()}
          className="pointer-events-none z-50 max-w-[300px] rounded-lg bg-surface px-2 py-1 text-[11.5px]"
          style={{ boxShadow: "var(--shadow-md)", color: "oklch(0.82 0.11 80)" }}
        >
          {message.text}
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
}
