import { Dialog } from "radix-ui";
import { type FormEvent, useState } from "react";
import { send } from "../connection/client";
import { useEditor } from "../connection/store";
import { DANGER } from "../elements/FileStatus";

const DEFAULT_WIDTH = 400;
const DEFAULT_HEIGHT = 300;
const BUTTON = { height: 26, padding: "0 12px", fontSize: 11.5 };
const FIELD =
  "h-[26px] w-full rounded-sm border border-neutral-700 bg-bg px-2 text-neutral-100 outline-none focus:border-accent";

export function openNewDrawing() {
  useEditor.setState({ newDrawing: { pending: false, error: null } });
}

/** Asks for a drawing's name and size, per the accepted design. */
export function NewDrawingDialog() {
  const state = useEditor((s) => s.newDrawing);
  const [name, setName] = useState("");
  const [width, setWidth] = useState(String(DEFAULT_WIDTH));
  const [height, setHeight] = useState(String(DEFAULT_HEIGHT));
  const trimmed = name.trim();

  const close = (open: boolean) => {
    if (!open) useEditor.setState({ newDrawing: null });
  };
  const create = (event: FormEvent) => {
    event.preventDefault();
    if (state?.pending) return;
    useEditor.setState({ newDrawing: { pending: true, error: null } });
    send({
      type: "new_drawing",
      name: trimmed || null,
      w: Number(width),
      h: Number(height),
    });
  };

  return (
    <Dialog.Root open={state !== null} onOpenChange={close}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-40 bg-black/30" />
        <Dialog.Content
          data-testid="new-drawing-dialog"
          aria-describedby={undefined}
          className="fixed top-1/2 left-1/2 z-50 w-[320px] -translate-x-1/2 -translate-y-1/2 rounded-lg bg-surface p-4 text-[12px] text-neutral-300"
          style={{ boxShadow: "var(--shadow-md)" }}
        >
          <Dialog.Title className="mb-3 text-[13px] font-medium text-neutral-100">
            New drawing
          </Dialog.Title>
          <form onSubmit={create} className="flex flex-col gap-3">
            <label className="flex flex-col gap-1">
              Name
              <input
                autoFocus
                aria-label="Name"
                className={FIELD}
                placeholder="optional"
                value={name}
                onChange={(e) => setName(e.target.value)}
              />
            </label>
            <div className="flex gap-3">
              <label className="flex flex-1 flex-col gap-1">
                Width
                <input
                  aria-label="Width"
                  className={FIELD}
                  type="number"
                  min={1}
                  value={width}
                  onChange={(e) => setWidth(e.target.value)}
                />
              </label>
              <label className="flex flex-1 flex-col gap-1">
                Height
                <input
                  aria-label="Height"
                  className={FIELD}
                  type="number"
                  min={1}
                  value={height}
                  onChange={(e) => setHeight(e.target.value)}
                />
              </label>
            </div>
            <div data-testid="new-drawing-file" className="text-neutral-500">
              File: assets/{trimmed || "drawing‹N›"}.kra
            </div>
            {state?.error && (
              <div role="alert" data-testid="new-drawing-error" style={{ color: DANGER }}>
                {state.error}
              </div>
            )}
            <div className="flex justify-end gap-2">
              <button type="submit" className="btn btn-primary" style={BUTTON}>
                Create
              </button>
              <Dialog.Close asChild>
                <button type="button" className="btn btn-secondary" style={BUTTON}>
                  Cancel
                </button>
              </Dialog.Close>
            </div>
          </form>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
