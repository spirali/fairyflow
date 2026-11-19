import {
  type CompletionContext,
  acceptCompletion,
  autocompletion,
  completionStatus,
  startCompletion,
} from "@codemirror/autocomplete";
import {
  defaultKeymap,
  history as textHistory,
  historyKeymap,
  indentLess,
} from "@codemirror/commands";
import { python } from "@codemirror/lang-python";
import { HighlightStyle, indentUnit, syntaxHighlighting } from "@codemirror/language";
import { Compartment, EditorState, Prec } from "@codemirror/state";
import { EditorView, keymap, placeholder } from "@codemirror/view";
import { tags } from "@lezer/highlight";
import { CircleNotchIcon, PlayIcon, StopIcon } from "@phosphor-icons/react";
import { useEffect, useRef } from "react";
import { requestCompletions, requestHistory, send } from "../connection/client";
import { setCtrlPickFromFocus } from "../app/useCtrlPick";
import { useEditor } from "../connection/store";
import { promptControl } from "./promptControl";

const PREVIEW_DELAY_MS = 80;
const INDENT = "    ";
const SMALL_BUTTON = { height: 20, padding: "0 8px", fontSize: 11 };

const highlight = HighlightStyle.define([
  { tag: tags.keyword, color: "var(--color-accent-300)" },
  { tag: [tags.string, tags.number], color: "var(--color-accent-2-400)" },
  { tag: tags.comment, color: "var(--color-neutral-500)" },
]);

const theme = EditorView.theme(
  {
    "&": { backgroundColor: "transparent", color: "var(--color-neutral-100)", flex: "1" },
    "&.cm-focused": { outline: "none" },
    ".cm-scroller": {
      fontFamily: '"JetBrains Mono", monospace',
      fontSize: "11.5px",
      lineHeight: "1.45",
      maxHeight: "150px",
      overflow: "auto",
    },
    ".cm-content": { padding: "0", caretColor: "var(--color-accent)" },
    ".cm-line": { padding: "0" },
    ".cm-cursor": { borderLeftColor: "var(--color-accent)" },
    ".cm-placeholder": { color: "var(--color-neutral-500)" },
    ".cm-tooltip-autocomplete": {
      backgroundColor: "var(--color-surface)",
      border: "none",
      boxShadow: "var(--shadow-lg)",
    },
    ".cm-tooltip-autocomplete ul": {
      fontFamily: '"JetBrains Mono", monospace !important',
      fontSize: "11.5px",
    },
    ".cm-tooltip-autocomplete ul li[aria-selected]": {
      backgroundColor: "var(--color-accent-800)",
      color: "var(--color-accent-100)",
    },
  },
  { dark: true },
);

async function completionSource(context: CompletionContext) {
  const text = context.state.doc.toString();
  const { from, items } = await requestCompletions(text, context.pos);
  if (items.length === 0) return null;
  return { from, options: items.map((label) => ({ label })), filter: false };
}

export function ConsolePrompt({ openHistory }: { openHistory: () => void }) {
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView | null>(null);
  const readOnly = useRef(new Compartment());
  const state = useEditor((s) => s.consoleState);
  const history = useRef<{ entries: string[]; index: number }>({ entries: [], index: -1 });
  const runRef = useRef<() => void>(() => {});
  const openHistoryRef = useRef(openHistory);
  openHistoryRef.current = openHistory;

  useEffect(() => {
    let previewTimer = 0;
    const editor = (): EditorView => view.current!;
    const setText = (text: string) => {
      const target = editor();
      target.dispatch({
        changes: { from: 0, to: target.state.doc.length, insert: text },
        selection: { anchor: text.length },
      });
    };
    const busy = () => useEditor.getState().consoleState !== "idle";

    const runCell = (target: EditorView, clear: boolean) => {
      const text = target.state.doc.toString();
      if (busy() || text.trim() === "") return true;
      history.current.index = -1;
      promptControl.clearOnSuccess = clear;
      send({ type: "console_run", text });
      return true;
    };
    runRef.current = () => runCell(editor(), true);

    const step = (direction: 1 | -1) => (target: EditorView) => {
      if (completionStatus(target.state) === "active") return false;
      const text = target.state.doc.toString();
      const current = history.current;
      const browsing = current.index >= 0 && text === current.entries[current.index];
      const lineNumber = target.state.doc.lineAt(target.state.selection.main.head).number;
      // Inside a cell's lines, the arrows move the cursor.
      if (direction === 1 && (lineNumber !== 1 || (text !== "" && !browsing))) return false;
      if (direction === -1 && (lineNumber !== target.state.doc.lines || !browsing)) return false;
      const move = (entries: string[], index: number) => {
        history.current = { entries, index };
        setText(index >= 0 ? entries[index] : "");
      };
      if (browsing) {
        const next = current.index + (direction === 1 ? -1 : 1);
        if (next >= current.entries.length) move(current.entries, -1);
        else if (next >= 0) move(current.entries, next);
      } else {
        void requestHistory().then((entries) => {
          if (entries.length > 0) move(entries, entries.length - 1);
        });
      }
      return true;
    };

    const tab = (target: EditorView) => {
      if (completionStatus(target.state) === "active") return acceptCompletion(target);
      const { head } = target.state.selection.main;
      const line = target.state.doc.lineAt(head);
      if (line.text.slice(0, head - line.from).trim() === "") {
        target.dispatch(target.state.replaceSelection(INDENT));
        return true;
      }
      startCompletion(target);
      return true;
    };

    view.current = new EditorView({
      parent: host.current!,
      state: EditorState.create({
        extensions: [
          python(),
          indentUnit.of(INDENT),
          textHistory(),
          syntaxHighlighting(highlight),
          placeholder("Shift+Enter to run"),
          autocompletion({
            override: [completionSource],
            activateOnTyping: false,
            icons: false,
            interactionDelay: 0,
          }),
          Prec.highest(
            keymap.of([
              { key: "Shift-Enter", run: (target) => runCell(target, true) },
              { key: "Mod-Enter", run: (target) => runCell(target, false) },
              { key: "ArrowUp", run: step(1) },
              { key: "ArrowDown", run: step(-1) },
              { key: "Tab", run: tab },
              { key: "Shift-Tab", run: indentLess },
              {
                key: "Mod-r",
                preventDefault: true,
                run: () => {
                  openHistoryRef.current();
                  return true;
                },
              },
              {
                key: "Mod-c",
                run: () => {
                  if (!busy()) return false;
                  send({ type: "console_interrupt" });
                  return true;
                },
              },
            ]),
          ),
          keymap.of([...defaultKeymap, ...historyKeymap]),
          readOnly.current.of(EditorState.readOnly.of(false)),
          EditorView.lineWrapping,
          theme,
          // The slide shows a crosshair while Ctrl is held with the prompt focused.
          EditorView.domEventHandlers({
            focus: () => setCtrlPickFromFocus(true),
            blur: () => setCtrlPickFromFocus(false),
          }),
          EditorView.updateListener.of((update) => {
            if (!update.docChanged) return;
            window.clearTimeout(previewTimer);
            const text = update.state.doc.toString();
            previewTimer = window.setTimeout(
              () => send({ type: "console_preview", text }),
              PREVIEW_DELAY_MS,
            );
          }),
        ],
      }),
    });

    promptControl.active = () => {
      const target = view.current;
      return !!target && target.hasFocus && target.state.doc.length > 0 && !busy();
    };
    promptControl.focused = () => !!view.current && view.current.hasFocus && !busy();
    promptControl.blur = () => view.current?.contentDOM.blur();
    promptControl.insert = (text) => {
      editor().dispatch(editor().state.replaceSelection(text));
      editor().focus();
    };
    promptControl.setText = setText;
    promptControl.clear = () => setText("");
    promptControl.focus = () => editor().focus();
    return () => {
      window.clearTimeout(previewTimer);
      view.current?.destroy();
      view.current = null;
    };
  }, []);

  const running = state !== "idle";
  useEffect(() => {
    view.current?.dispatch({
      effects: readOnly.current.reconfigure(EditorState.readOnly.of(running)),
    });
  }, [running]);

  return (
    <div className="flex min-h-[30px] items-start gap-2 rounded-md border border-accent px-2 py-[6px]">
      <div ref={host} data-testid="console-prompt" className="min-w-0 flex-1" />
      {state === "idle" && (
        <button
          className="btn btn-secondary -my-[2px] flex items-center gap-1"
          style={SMALL_BUTTON}
          onClick={() => runRef.current()}
        >
          <PlayIcon size={12} /> Run
        </button>
      )}
      {running && <CircleNotchIcon size={13} className="mt-[2px] animate-spin text-accent-300" />}
      {(state === "running" || state === "interrupted") && (
        <button
          className="btn btn-secondary -my-[2px] flex items-center gap-1"
          style={SMALL_BUTTON}
          onClick={() => send({ type: "console_interrupt" })}
        >
          <StopIcon size={12} /> Stop
        </button>
      )}
    </div>
  );
}
