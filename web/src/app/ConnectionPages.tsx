import { useEffect, useRef } from "react";
import { reconnect } from "../connection/client";
import { useEditor } from "../connection/store";

// Feature 015, US5: the editor says plainly when it cannot work, instead of staying silent.

function Page({ testId, title, children }: { testId: string; title: string; children: string }) {
  return (
    <main data-testid={testId} className="grid h-screen place-items-center bg-bg px-4 text-neutral-300">
      <div className="flex max-w-[460px] flex-col gap-2 text-center">
        <h1 className="text-[15px] font-semibold text-neutral-100">{title}</h1>
        <p className="text-[13px] text-neutral-400">{children}</p>
      </div>
    </main>
  );
}

/** The editor was opened without its access key, such as a copied address bar (FR-025). */
export function EditorNoKey() {
  return (
    <Page testId="editor-no-key" title="This link is missing its access key">
      Open the link printed when the editor started. It ends with #secret=…, which the address bar
      hides once the editor has opened.
    </Page>
  );
}

/** The server refused the key, often because the editor was restarted (FR-026). */
export function EditorKeyRefused() {
  return (
    <Page testId="editor-key-refused" title="This access key was not accepted">
      The editor may have been restarted. Open the link it printed when it started.
    </Page>
  );
}

const REASONS: Record<string, string> = {
  unreachable: "The editor is still unreachable.",
  restarted: "The editor was restarted with a new access key. Open the link it printed.",
};

/** Over the dimmed editor while the server cannot be reached; blocks input (FR-027, FR-028). */
export function ConnectionLost() {
  const reason = useEditor((s) => s.lostReason);
  const button = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    // Keyboard focus leaves the fields under the overlay.
    button.current?.focus();
  }, [reason]);
  return (
    <div
      data-testid="connection-lost"
      role="alertdialog"
      aria-modal="true"
      aria-labelledby="connection-lost-title"
      className="fixed inset-0 z-[100] grid place-items-center bg-black/60 px-4"
      onPointerDown={(event) => event.stopPropagation()}
      onKeyDownCapture={(event) => {
        if (event.key !== "Enter" && event.key !== " " && event.key !== "Tab") event.preventDefault();
      }}
    >
      <div
        className="flex max-w-[420px] flex-col gap-3 rounded-[10px] bg-surface p-4 text-[13px] text-neutral-300"
        style={{ boxShadow: "var(--shadow-lg)" }}
      >
        <h1 id="connection-lost-title" className="text-[14px] font-semibold text-neutral-100">
          Connection to the editor lost
        </h1>
        <p>Changes made now would not be saved.</p>
        {reason && REASONS[reason] && (
          <p data-testid="connection-lost-reason" className="text-warning">
            {REASONS[reason]}
          </p>
        )}
        <button ref={button} type="button" className="btn btn-primary self-start" onClick={reconnect}>
          Reconnect
        </button>
      </div>
    </div>
  );
}
