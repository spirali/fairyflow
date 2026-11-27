import { useEffect, useRef, useState } from "react";
import type { SelectionStyle } from "../connection/generated/SelectionStyle";
import { useEditor } from "../connection/store";
import { FieldNote, INPUT, inputBorder } from "./fields/Field";
import { panelEdit, useField } from "./usePanelEdit";

const BUTTON =
  "h-[24px] rounded-sm border border-divider px-2 text-[11.5px] text-neutral-200 hover:bg-neutral-800 disabled:cursor-not-allowed disabled:text-neutral-600 disabled:hover:bg-transparent";

/** The name of a new style: Enter makes it from the element, Escape closes. */
function NamePrompt({ id }: { id: string }) {
  const [text, setText] = useState("");
  const [state, dispatch] = useField();
  const sent = useRef(false);
  const input = useRef<HTMLInputElement>(null);
  const close = () => useEditor.setState({ newStylePrompt: false });
  useEffect(() => input.current?.focus(), []);
  // The field is idle again once the change it sent was applied.
  useEffect(() => {
    if (sent.current && state.request === null && state.error === null) close();
  }, [state.request, state.error]);
  return (
    <div className="flex w-full flex-col gap-[2px]">
      <input
        ref={input}
        data-testid="style-name-input"
        aria-label="style name"
        placeholder="style name"
        value={text}
        className={`${INPUT} ${inputBorder(state.error)}`}
        onChange={(event) => setText(event.target.value)}
        onKeyDown={(event) => {
          if (event.key === "Escape") {
            event.preventDefault();
            close();
          }
          if (event.key === "Enter" && text.trim() !== "") {
            event.preventDefault();
            sent.current = true;
            dispatch({ type: "commit", request: panelEdit([id], { type: "new_style", name: text.trim() }) });
          }
        }}
      />
      <FieldNote error={state.error} hint={null} />
    </div>
  );
}

/**
 * The actions of the Style tab (feature 028, contracts/panel.md): reset every property to the
 * style, and for one element make a style of it or move what is set on it into its style.
 */
export function StyleActions({
  targets,
  style,
  readOnly,
}: {
  targets: string[];
  style: SelectionStyle;
  readOnly: boolean;
}) {
  const prompt = useEditor((s) => s.newStylePrompt);
  const single = targets.length === 1 ? targets[0] : null;
  // The prompt belongs to the element it was opened on.
  useEffect(() => () => useEditor.setState({ newStylePrompt: false }), [single]);
  if (readOnly) return null;
  return (
    <div data-testid="style-actions" className="flex flex-wrap gap-1 border-t border-divider pt-3">
      <button
        type="button"
        data-testid="style-reset-all"
        disabled={!style.overrides}
        title={style.overrides ? undefined : "Nothing is set on the selection."}
        className={BUTTON}
        onClick={() => panelEdit(targets, { type: "inherit", member: null })}
      >
        Reset all to style
      </button>
      {single && (
        <button
          type="button"
          data-testid="style-new"
          className={BUTTON}
          onClick={() => useEditor.setState({ newStylePrompt: true })}
        >
          New style from selection…
        </button>
      )}
      {single && style.overrides && style.name !== null && (
        <button
          type="button"
          data-testid="style-update"
          className={BUTTON}
          onClick={() => panelEdit(targets, { type: "update_style" })}
        >
          Update style "{style.name}"
        </button>
      )}
      {single && prompt && <NamePrompt id={single} />}
    </div>
  );
}
