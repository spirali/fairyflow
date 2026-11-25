import { Dialog } from "radix-ui";
import { send } from "../connection/client";
import { useEditor } from "../connection/store";

const BUTTON = { height: 26, padding: "0 12px", fontSize: 11.5 };

function close() {
  useEditor.setState({ confirmBreak: null });
}

/**
 * "This would break references" for a component edit made in the interface (feature 023,
 * FR-012): the references it lists report the missing element once applied. "Apply anyway"
 * runs the edit with `force=True` in the console, so it is echoed.
 */
export function ConfirmBreakDialog() {
  const question = useEditor((s) => s.confirmBreak);
  if (!question) return null;
  return (
    <Dialog.Root open onOpenChange={(open) => !open && close()}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-40 bg-black/30" />
        <Dialog.Content
          data-testid="confirm-break"
          aria-describedby={undefined}
          className="fixed top-1/2 left-1/2 z-50 w-[420px] -translate-x-1/2 -translate-y-1/2 rounded-lg bg-surface p-4 text-[12px] text-neutral-300"
          style={{ boxShadow: "var(--shadow-md)" }}
        >
          <Dialog.Title className="mb-2 text-[13px] font-medium text-neutral-100">
            This change removes parts that are referred to
          </Dialog.Title>
          <p className="mb-2">These expressions will report a missing element:</p>
          <ul data-testid="confirm-break-references" className="mb-3 flex flex-col gap-1 font-mono text-[11.5px]">
            {question.references.map((reference) => (
              <li key={reference} className="rounded-sm bg-bg px-2 py-1 text-neutral-100">
                {reference}
              </li>
            ))}
          </ul>
          <div className="flex justify-end gap-2">
            <button
              data-testid="confirm-break-apply"
              className="btn btn-primary"
              style={BUTTON}
              onClick={() => {
                send({ type: "console_run", text: question.command });
                close();
              }}
            >
              Apply anyway
            </button>
            <button
              autoFocus
              data-testid="confirm-break-cancel"
              className="btn btn-secondary"
              style={BUTTON}
              onClick={close}
            >
              Cancel
            </button>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
