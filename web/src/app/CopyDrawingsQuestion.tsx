import { Dialog } from "radix-ui";
import { send } from "../connection/client";
import type { CopyDrawingsChoice as Choice } from "../connection/generated/CopyDrawingsChoice";
import { useEditor } from "../connection/store";

const BUTTON = { height: 26, padding: "0 12px", fontSize: 11.5 };

function answer(request: number, choice: Choice) {
  send({ type: "copy_drawings_answer", request, choice });
  useEditor.setState({ copyDrawingsQuestion: null });
}

/** "Own files or share?" for copies of Krita drawings (feature 016, FR-009). */
export function CopyDrawingsQuestion() {
  const question = useEditor((s) => s.copyDrawingsQuestion);
  if (!question) return null;
  const { request, count } = question;
  return (
    <Dialog.Root open onOpenChange={(open) => !open && answer(request, "cancel")}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-40 bg-black/30" />
        <Dialog.Content
          data-testid="copy-drawings-question"
          aria-describedby={undefined}
          className="fixed top-1/2 left-1/2 z-50 w-[340px] -translate-x-1/2 -translate-y-1/2 rounded-lg bg-surface p-4 text-[12px] text-neutral-300"
          style={{ boxShadow: "var(--shadow-md)" }}
        >
          <Dialog.Title className="mb-2 text-[13px] font-medium text-neutral-100">
            Copy {count === 1 ? "a drawing" : `${count} drawings`}
          </Dialog.Title>
          <p className="mb-3">
            Give the {count === 1 ? "copy its own file" : "copies their own files"}, or share the{" "}
            {count === 1 ? "file" : "files"} with the {count === 1 ? "original" : "originals"}? Editing a
            shared file in Krita changes both.
          </p>
          <div className="flex justify-end gap-2">
            <button
              autoFocus
              data-testid="copy-drawings-own"
              className="btn btn-primary"
              style={BUTTON}
              onClick={() => answer(request, "copy")}
            >
              Own files
            </button>
            <button
              data-testid="copy-drawings-share"
              className="btn btn-secondary"
              style={BUTTON}
              onClick={() => answer(request, "share")}
            >
              Share files
            </button>
            <button
              data-testid="copy-drawings-cancel"
              className="btn btn-secondary"
              style={BUTTON}
              onClick={() => answer(request, "cancel")}
            >
              Cancel
            </button>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
