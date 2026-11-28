import { defaultKeymap, history, historyKeymap } from "@codemirror/commands";
import { python } from "@codemirror/lang-python";
import { HighlightStyle, StreamLanguage, syntaxHighlighting } from "@codemirror/language";
import { toml } from "@codemirror/legacy-modes/mode/toml";
import { EditorState } from "@codemirror/state";
import { EditorView, keymap, lineNumbers } from "@codemirror/view";
import { tags } from "@lezer/highlight";
import { XIcon } from "@phosphor-icons/react";
import { Dialog } from "radix-ui";
import { useEffect, useRef, useState } from "react";
import { send } from "../connection/client";
import { codeTrusted, useEditor } from "../connection/store";

const highlight = HighlightStyle.define([
  { tag: tags.keyword, color: "var(--color-accent-300)" },
  { tag: [tags.string, tags.number, tags.bool], color: "var(--color-accent-2-400)" },
  { tag: tags.comment, color: "var(--color-neutral-500)" },
  { tag: [tags.heading, tags.propertyName], color: "var(--color-accent-200)" },
]);

const theme = EditorView.theme(
  {
    "&": { backgroundColor: "var(--color-bg)", color: "var(--color-neutral-100)", height: "100%" },
    "&.cm-focused": { outline: "none" },
    ".cm-scroller": { fontFamily: '"JetBrains Mono", monospace', fontSize: "12px", lineHeight: "1.5" },
    ".cm-content": { caretColor: "var(--color-accent)" },
    ".cm-cursor": { borderLeftColor: "var(--color-accent)" },
    ".cm-gutters": {
      backgroundColor: "var(--color-bg)",
      color: "var(--color-neutral-600)",
      border: "none",
    },
    ".cm-error-line": { backgroundColor: "color-mix(in srgb, var(--color-danger) 15%, transparent)" },
  },
  { dark: true },
);

const NAMES = { settings: "project.toml", prologue: "prologue.py" } as const;

/** Opens project.toml or prologue.py in the editor (FR-018). */
export function openProjectFile(file: "settings" | "prologue"): void {
  send({ type: "open_project_file", file });
}

/**
 * The project file editor of the feature 012 design addendum: a modal with the file's source,
 * saved with Ctrl+S. Settings that are not valid show their line and are not saved; a file
 * changed on disk asks before it is overwritten; closing with changes asks first.
 */
export function ProjectFileEditor() {
  const state = useEditor((s) => s.projectFile);
  // A callback ref: the dialog's portal attaches its content after the first render.
  const [host, setHost] = useState<HTMLDivElement | null>(null);
  const view = useRef<EditorView | null>(null);
  // A trusted project's code runs when it is saved.
  const trusted = useEditor((s) => codeTrusted(s.codeStatus));
  const [dirty, setDirty] = useState(false);
  const [confirmClose, setConfirmClose] = useState(false);

  const save = (digest?: string) => {
    const current = useEditor.getState().projectFile;
    if (!current || !view.current) return;
    useEditor.setState({ projectFile: { ...current, saving: true, error: null, conflict: null } });
    send({
      type: "save_project_file",
      file: current.file,
      text: view.current.state.doc.toString(),
      base_digest: digest ?? current.digest,
    });
  };

  useEffect(() => {
    if (!state || !host) return;
    const created = new EditorView({
      parent: host,
      state: EditorState.create({
        doc: state.saved,
        extensions: [
          history(),
          lineNumbers(),
          keymap.of([
            { key: "Mod-s", run: () => (save(), true), preventDefault: true },
            ...historyKeymap,
            ...defaultKeymap,
          ]),
          state.file === "prologue" ? python() : StreamLanguage.define(toml),
          syntaxHighlighting(highlight),
          theme,
          EditorView.updateListener.of((update) => {
            if (update.docChanged) setDirty(update.state.doc.toString() !== state.saved);
          }),
        ],
      }),
    });
    view.current = created;
    setDirty(false);
    created.focus();
    return () => {
      created.destroy();
      view.current = null;
    };
    // A new text from the server (opening, or reloading after a conflict) makes a new editor.
  }, [state?.file, state?.version, host]);

  if (!state) return null;
  const close = () => {
    if (dirty && !confirmClose) return setConfirmClose(true);
    setConfirmClose(false);
    useEditor.setState({ projectFile: null });
  };
  const name = NAMES[state.file];
  return (
    <Dialog.Root open onOpenChange={(next) => !next && close()}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-40 bg-black/30" />
        <Dialog.Content
          data-testid="project-file-editor"
          data-file={state.file}
          aria-describedby={undefined}
          className="fixed top-1/2 left-1/2 z-50 flex w-[720px] max-w-[calc(100vw-32px)] -translate-x-1/2 -translate-y-1/2 flex-col gap-3 rounded-[14px] bg-surface p-[14px] text-[12px] text-neutral-300"
          style={{ boxShadow: "var(--shadow-lg)", height: "min(80vh, 640px)" }}
        >
          <header className="flex items-center gap-2">
            <Dialog.Title className="m-0 font-mono text-[12px] text-neutral-100">{name}</Dialog.Title>
            {dirty && (
              <span
                data-testid="project-file-dirty"
                title="Not saved"
                className="h-[6px] w-[6px] rounded-full bg-accent"
              />
            )}
            <button type="button" aria-label="Close" onClick={close} className="ml-auto text-neutral-400">
              <XIcon size={14} />
            </button>
          </header>
          {state.conflict && (
            <div
              data-testid="project-file-conflict"
              className="flex items-center gap-2 rounded-sm border border-warning px-2 py-[6px] text-warning"
            >
              <span className="flex-1">This file changed outside the editor.</span>
              <button
                type="button"
                className="btn btn-secondary"
                style={{ height: 24, padding: "0 10px", fontSize: 11.5 }}
                onClick={() => openProjectFile(state.file)}
              >
                Reload
              </button>
              <button
                type="button"
                data-testid="project-file-overwrite"
                className="btn btn-primary"
                style={{ height: 24, padding: "0 10px", fontSize: 11.5 }}
                onClick={() => save(state.conflict ?? undefined)}
              >
                Overwrite
              </button>
            </div>
          )}
          <div ref={setHost} data-testid="project-file-text" className="min-h-0 flex-1 overflow-auto rounded-sm" />
          {state.error && (
            <p data-testid="project-file-error" className="m-0 text-[11.5px] text-danger">
              ⚠ {state.error.line !== null ? `Line ${state.error.line}: ` : ""}
              {state.error.message}
            </p>
          )}
          {confirmClose ? (
            <footer data-testid="project-file-discard" className="flex items-center justify-end gap-2">
              <span className="flex-1 text-neutral-300">Discard changes to {name}?</span>
              <button
                type="button"
                className="btn btn-ghost"
                style={{ height: 24, padding: "0 10px", fontSize: 11.5 }}
                onClick={() => setConfirmClose(false)}
              >
                Keep editing
              </button>
              <button
                type="button"
                className="btn btn-primary"
                style={{ height: 24, padding: "0 10px", fontSize: 11.5 }}
                onClick={close}
              >
                Discard
              </button>
            </footer>
          ) : (
            <footer className="flex items-center justify-end gap-2">
              {state.file === "prologue" && trusted && (
                <button
                  type="button"
                  data-testid="withdraw-trust"
                  className="btn btn-ghost mr-auto"
                  style={{ height: 24, padding: "0 10px", fontSize: 11.5 }}
                  onClick={() => send({ type: "withdraw_trust" })}
                >
                  Stop trusting project code
                </button>
              )}
              <button
                type="button"
                className="btn btn-ghost"
                style={{ height: 24, padding: "0 10px", fontSize: 11.5 }}
                onClick={close}
              >
                Cancel
              </button>
              <button
                type="button"
                data-testid="project-file-save"
                disabled={state.saving}
                className="btn btn-primary"
                style={{ height: 24, padding: "0 10px", fontSize: 11.5 }}
                onClick={() => save()}
              >
                {state.file === "prologue" && trusted ? "Save and run" : "Save"}
              </button>
            </footer>
          )}
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
