import { defaultKeymap, history, historyKeymap } from "@codemirror/commands";
import {
  EditorState,
  type Extension,
  RangeSetBuilder,
  StateEffect,
  StateField,
} from "@codemirror/state";
import {
  Decoration,
  type DecorationSet,
  EditorView,
  keymap,
  lineNumbers,
  MatchDecorator,
  ViewPlugin,
  type ViewUpdate,
} from "@codemirror/view";
import { ArrowUpRightIcon, CodeIcon, SigmaIcon, TextTIcon } from "@phosphor-icons/react";
import { useEffect, useRef, useState } from "react";
import { send } from "../connection/client";
import { useEditor } from "../connection/store";

const DANGER = "var(--color-danger)";

const tagMark = Decoration.mark({ class: "cm-markup-tag" });
const tagMatcher = new MatchDecorator({
  regexp: /«[^«»]*»/g,
  decoration: () => tagMark,
});
const tagHighlight = ViewPlugin.fromClass(
  class {
    decorations: DecorationSet;
    constructor(view: EditorView) {
      this.decorations = tagMatcher.createDeco(view);
    }
    update(update: ViewUpdate) {
      this.decorations = tagMatcher.updateDeco(update, this.decorations);
    }
  },
  { decorations: (plugin) => plugin.decorations },
);

const setProblem = StateEffect.define<{ from: number; to: number } | null>();
const problemMark = Decoration.mark({ class: "cm-markup-error" });
const problemField = StateField.define<DecorationSet>({
  create: () => Decoration.none,
  update(marks, transaction) {
    let next = marks.map(transaction.changes);
    for (const effect of transaction.effects) {
      if (effect.is(setProblem)) {
        const builder = new RangeSetBuilder<Decoration>();
        const size = transaction.newDoc.length;
        if (effect.value) {
          const from = Math.min(effect.value.from, size);
          const to = Math.min(Math.max(effect.value.to, from + 1), size);
          if (from < to) builder.add(from, to, problemMark);
        }
        next = builder.finish();
      }
    }
    return next;
  },
  provide: (field) => EditorView.decorations.from(field),
});

const theme = EditorView.theme(
  {
    "&": {
      backgroundColor: "var(--color-bg)",
      color: "var(--color-neutral-100)",
      height: "100%",
    },
    "&.cm-focused": { outline: "none" },
    ".cm-scroller": {
      fontFamily: '"JetBrains Mono", monospace',
      fontSize: "11.5px",
      lineHeight: "1.5",
      overflow: "auto",
    },
    ".cm-content": { caretColor: "var(--color-accent)" },
    ".cm-cursor": { borderLeftColor: "var(--color-accent)" },
    ".cm-gutters": {
      backgroundColor: "transparent",
      border: "none",
      color: "var(--color-neutral-600)",
    },
    ".cm-markup-tag": { color: "var(--color-accent-300)" },
    ".cm-markup-error": {
      textDecoration: `underline wavy ${DANGER}`,
      textUnderlineOffset: "3px",
    },
    "&.cm-focused .cm-selectionBackground, .cm-selectionBackground": {
      backgroundColor: "var(--color-accent-800)",
    },
  },
  { dark: true },
);

/** The first of `tag1`, `tag2`, … not already used in the text. */
function freeTagName(text: string): string {
  for (let n = 1; ; n += 1) {
    const name = `tag${n}`;
    if (!text.includes(`«${name}:`)) return name;
  }
}

/** Turns the selection into a tag, leaving its name selected to be typed over. */
function wrapInTag(view: EditorView): boolean {
  const { from, to } = view.state.selection.main;
  if (from === to) return false;
  const name = freeTagName(view.state.doc.toString());
  const inner = view.state.sliceDoc(from, to);
  const insert = `«${name}:${inner}»`;
  view.dispatch({
    changes: { from, to, insert },
    selection: { anchor: from + 1, head: from + 1 + name.length },
  });
  return true;
}

/** The tag around the selection, tagging the selection first if it has none. */
function tagForArrow(view: EditorView): string | null {
  const text = view.state.doc.toString();
  const { from, to } = view.state.selection.main;
  for (const match of text.matchAll(/«([A-Za-z_][A-Za-z0-9_]*):[^»]*»/g)) {
    const start = match.index ?? 0;
    const end = start + match[0].length;
    if (from >= start && to <= end) return match[1];
  }
  if (from === to) return null;
  const name = freeTagName(text);
  view.dispatch({
    changes: { from, to, insert: `«${name}:${view.state.sliceDoc(from, to)}»` },
  });
  return name;
}

/**
 * Ends the editing session at once in the window, so the next key goes to the shortcuts and a
 * late blur cannot close a newer session; the server's `editor_closed` follows.
 */
function finish(id: string, type: "editor_commit" | "editor_cancel"): void {
  if (useEditor.getState().markup?.id !== id) return;
  send({ type });
  useEditor.setState({ markup: null, markupProblem: null });
  // Keys typed before the editor unmounts go to the shortcuts, not into the closed editor.
  const active = document.activeElement;
  if (active instanceof HTMLElement && active.closest("[data-testid=markup-editor]")) active.blur();
}

const KIND_ICONS: Record<string, typeof TextTIcon> = { code: CodeIcon, math: SigmaIcon };

/** A text, code or math element shown in the Text tab before its editing session starts. */
export interface ShownSource {
  id: string;
  kind: string;
  source: string;
}

/**
 * The markup editor. Given `element` (the Text tab, feature 012), the editor shows that element's
 * source at once, but its session starts only when it gets focus, so keys typed elsewhere stay
 * shortcuts and nothing is sent before then (FR-012, research R-12).
 */
export function MarkupEditor({
  embedded = false,
  element,
}: {
  embedded?: boolean;
  element?: ShownSource;
}) {
  const stored = useEditor((s) => s.markup);
  const session = element ? (stored?.id === element.id ? stored : null) : stored;
  const problem = useEditor((s) => (session ? s.markupProblem : null));
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView | null>(null);
  const [language, setLanguage] = useState(session?.language ?? "");
  const target = session ?? element ?? null;
  // The session for the editor's handlers, which outlive a render.
  const sessionRef = useRef(session);
  sessionRef.current = session;
  // Set once the editor asked the server for a session; edits are sent from then on.
  const opened = useRef(false);

  useEffect(() => {
    if (!target) return;
    const id = target.id;
    opened.current = session !== null;
    const extensions: Extension[] = [
      history(),
      // A formula's source is Typst, which has no tags.
      target.kind === "math"
        ? []
        : keymap.of([
            { key: "Mod-t", run: wrapInTag, preventDefault: true },
            { key: "Alt-t", run: wrapInTag, preventDefault: true },
          ]),
      keymap.of([
        {
          key: "Escape",
          run: (editorView) => {
            const current = sessionRef.current;
            if (!current) {
              editorView.contentDOM.blur();
              return true;
            }
            // A new element keeps what was typed and leaves the tool (FR-008); an existing one
            // drops the edit.
            finish(current.id, current.pending ? "editor_commit" : "editor_cancel");
            if (current.pending) useEditor.getState().setTool("select");
            return true;
          },
        },
        {
          key: "Mod-Enter",
          run: () => {
            finish(id, "editor_commit");
            return true;
          },
        },
        ...historyKeymap,
        ...defaultKeymap,
      ]),
      theme,
      target.kind === "math" ? [] : tagHighlight,
      problemField,
      target.kind === "code" ? lineNumbers() : [],
      EditorView.lineWrapping,
      EditorView.domEventHandlers({
        // Focus starts the session; until then the editor only shows the source.
        focus: () => {
          if (!opened.current && useEditor.getState().markup?.id !== id) {
            send({ type: "open_editor", id });
          }
          opened.current = true;
          return false;
        },
      }),
      EditorView.updateListener.of((update) => {
        const external = update.transactions.some((t) => t.isUserEvent("external"));
        if (update.docChanged && opened.current && !external) {
          send({ type: "editor_update", source: update.state.doc.toString() });
        }
      }),
    ];
    const created = new EditorView({
      parent: host.current!,
      state: EditorState.create({ doc: target.source, extensions }),
    });
    view.current = created;
    if (session) created.focus();
    return () => {
      created.destroy();
      view.current = null;
    };
    // One editor per element: a session opening on the shown element keeps it.
  }, [target?.id]);

  // A session opened another way (double-click, Enter) focuses the editor already shown.
  useEffect(() => {
    if (session && view.current && !view.current.hasFocus) {
      opened.current = true;
      view.current.focus();
    }
    if (!session) opened.current = false;
  }, [session?.id]);

  // While no session is open, the editor follows changes made elsewhere, such as the console.
  useEffect(() => {
    const editorView = view.current;
    if (!editorView || session || !element) return;
    const current = editorView.state.doc.toString();
    if (current !== element.source) {
      editorView.dispatch({
        changes: { from: 0, to: current.length, insert: element.source },
        userEvent: "external",
      });
    }
  }, [element?.source, session !== null]);

  useEffect(() => {
    view.current?.dispatch({
      effects: setProblem.of(problem && { from: problem.from, to: problem.to }),
    });
  }, [problem]);

  useEffect(() => {
    if (session) setLanguage(session.language);
  }, [session?.id]);

  if (!target) return null;
  const KindIcon = KIND_ICONS[target.kind] ?? TextTIcon;
  const chooseLanguage = (value: string) => {
    setLanguage(value);
    if (session?.languages.some((known) => known.toLowerCase() === value.toLowerCase())) {
      send({ type: "editor_set_language", language: value });
    }
  };
  return (
    <section
      data-testid="markup-editor"
      data-docs-region={embedded ? undefined : "properties"}
      data-session={session ? "open" : undefined}
      onBlur={(event) => {
        // Moving between the text and the language box stays in the session.
        if (!event.currentTarget.contains(event.relatedTarget)) {
          opened.current = false;
          if (session) finish(session.id, "editor_commit");
        }
      }}
      className={
        embedded
          ? "flex min-h-[200px] min-w-0 flex-col gap-2 border-t border-divider pt-3"
          : "flex min-h-0 min-w-0 flex-col gap-2 border-l border-neutral-800 bg-surface p-[10px]"
      }
    >
      <header className="flex items-center gap-2">
        <KindIcon size={14} className="shrink-0 text-neutral-300" />
        {session?.pending ? (
          <span data-testid="markup-pending" className="min-w-0 flex-1 truncate text-neutral-400">
            {session.kind === "math" ? "Math" : `new ${session.kind}`}
          </span>
        ) : (
          <span className="min-w-0 flex-1 truncate text-neutral-200">
            {target.kind === "math" ? `Math · ${target.id}` : target.id}
          </span>
        )}
      </header>
      {/* Laid out the same with or without focus, so starting to type moves nothing; leaving the
          editor commits, so it needs no Done button (feature 012). */}
      {target.kind === "code" && (
        <div className="flex items-center gap-1">
          <button
            type="button"
            data-testid="arrow-to-token"
            disabled={!session}
            title={
              session
                ? "Arrow to the selected token, tagging it first if needed"
                : "Click into the code and select a token first"
            }
            className="btn btn-secondary flex items-center gap-1"
            style={{ height: 24, padding: "0 10px", fontSize: 11.5 }}
            // Keeps the focus in the code, so the click does not end the session first.
            onMouseDown={(event) => event.preventDefault()}
            onClick={() => {
              const editor = view.current;
              const tag = editor && tagForArrow(editor);
              if (tag) send({ type: "arrow_to_token", tag });
            }}
          >
            <ArrowUpRightIcon size={12} />
            Arrow to token
          </button>
        </div>
      )}
      {/* The Text tab shows the language as a panel row instead. */}
      {!element && session?.kind === "code" && (
        <label className="flex items-center gap-2 text-[11.5px] text-neutral-400">
          Language
          <input
            data-testid="language-select"
            list="markup-languages"
            value={language}
            onChange={(event) => chooseLanguage(event.target.value)}
            spellCheck={false}
            className="min-w-0 flex-1 rounded-sm bg-bg px-2 py-[3px] text-neutral-100"
          />
          <datalist id="markup-languages">
            {session.languages.map((name) => (
              <option key={name} value={name} />
            ))}
          </datalist>
        </label>
      )}
      <div ref={host} data-testid="markup-text" className="min-h-0 flex-1 overflow-hidden rounded-sm" />
      {problem && (
        <p data-testid="markup-error" className="text-[11.5px]" style={{ color: DANGER }}>
          {problem.message}
        </p>
      )}
    </section>
  );
}
