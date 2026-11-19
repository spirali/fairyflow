import { PlusIcon, XIcon } from "@phosphor-icons/react";
import { useEffect, useState } from "react";
import type { VariableView } from "../connection/generated/VariableView";
import { FieldNote, INPUT, inputBorder, useTextCommit } from "./fields/Field";
import { useEditor } from "../connection/store";
import { panelEdit, useField } from "./usePanelEdit";

const TYPES = ["number", "bool", "string", "point", "color"];

/** What a field shows for a variable: its expression with `=`, or its value. */
export function variableText(variable: VariableView): string {
  return variable.kind === "expr" ? `=${variable.text ?? ""}` : variable.value;
}

/** The variable's name; a double-click renames it, and what reads it is rewritten. */
function RenameName({ id, variable, readOnly }: { id: string; variable: VariableView; readOnly: boolean }) {
  const [editing, setEditing] = useState(false);
  const request = useEditor((s) => s.variablesRequest);
  // The palette's "Rename variable" starts the same edit.
  useEffect(() => {
    if (request?.action === "rename" && request.name === variable.name && !readOnly) setEditing(true);
  }, [request?.n]);
  const [state, dispatch] = useField();
  const [text, setText] = useState(variable.name);
  const finish = () => {
    const next = text.trim();
    if (next === "" || next === variable.name) {
      setEditing(false);
      setText(variable.name);
      return;
    }
    dispatch({
      type: "commit",
      request: panelEdit([id], { type: "variable", action: "rename", name: variable.name, ty: null, text: next }),
    });
    setEditing(false);
  };
  if (!editing) {
    return (
      <span
        data-testid={`variable-name-${variable.name}`}
        className="flex h-[24px] items-center truncate text-neutral-400"
        title={`${variable.type}${readOnly ? "" : " · double-click to rename"}`}
        onDoubleClick={() => !readOnly && setEditing(true)}
      >
        {variable.name}
        {state.error && (
          <span className="ml-1 text-warning" title={state.error}>
            !
          </span>
        )}
      </span>
    );
  }
  return (
    <input
      autoFocus
      data-testid={`variable-rename-${variable.name}`}
      aria-label={`rename ${variable.name}`}
      value={text}
      className={`${INPUT} min-w-0`}
      onChange={(event) => setText(event.target.value)}
      onBlur={finish}
      onKeyDown={(event) => {
        if (event.key === "Enter") finish();
        if (event.key === "Escape") {
          setEditing(false);
          setText(variable.name);
        }
      }}
    />
  );
}

function VariableRow({ id, variable, readOnly }: { id: string; variable: VariableView; readOnly: boolean }) {
  const display = variableText(variable);
  const { state, dispatch, text, commit, onKeyDown } = useTextCommit(
    [id],
    (typed) => ({ type: "variable", action: "set", name: variable.name, ty: variable.type, text: typed }),
    display,
  );
  const error = state.error ?? variable.error;
  return (
    <div data-testid={`variable-${variable.name}`} className="contents">
      <RenameName id={id} variable={variable} readOnly={readOnly} />
      <div className="flex min-w-0 flex-col gap-[2px]">
        <div className="flex gap-1">
          <input
            data-testid={`variable-field-${variable.name}`}
            aria-label={variable.name}
            value={text}
            disabled={readOnly || variable.kind === "keys"}
            placeholder={variable.kind === "keys" ? `${variable.keys} keys` : undefined}
            className={`${INPUT} ${inputBorder(error)} min-w-0 flex-1`}
            onChange={(event) => dispatch({ type: "type", text: event.target.value })}
            onBlur={commit}
            onKeyDown={onKeyDown}
          />
          {!readOnly && (
            <button
              type="button"
              data-testid={`variable-remove-${variable.name}`}
              aria-label={`remove ${variable.name}`}
              className="px-1 text-neutral-500 hover:text-neutral-200"
              onClick={() => panelEdit([id], { type: "variable", action: "remove", name: variable.name, ty: null, text: null })}
            >
              <XIcon size={12} />
            </button>
          )}
        </div>
        {variable.kind === "keys" && <FieldNote error={null} hint={`${variable.value} · keyed in the timeline`} />}
        <FieldNote error={error} hint={null} />
      </div>
    </div>
  );
}

/** A group's variables, and a way to add one (contracts/ui-behavior.md "Variables section"). */
export function VariablesSection({
  id,
  variables,
  readOnly,
  title = "Variables",
}: {
  id: string;
  variables: VariableView[];
  readOnly: boolean;
  title?: string;
}) {
  const [adding, setAdding] = useState(false);
  // The palette's "Add variable" opens the form.
  const request = useEditor((s) => s.variablesRequest);
  useEffect(() => {
    if (request?.action === "add") setAdding(true);
  }, [request?.n]);
  const [name, setName] = useState("");
  const [ty, setTy] = useState("number");
  const [value, setValue] = useState("");
  const [state, dispatch] = useField();
  const [sent, setSent] = useState(false);
  const add = () => {
    setSent(true);
    const request = panelEdit([id], {
      type: "variable",
      action: "set",
      name: name.trim(),
      ty,
      text: value.trim() === "" ? null : value,
    });
    dispatch({ type: "commit", request });
  };
  // The form closes once the server has applied it.
  useEffect(() => {
    if (sent && state.request === null && state.error === null) {
      setSent(false);
      setAdding(false);
      setName("");
      setValue("");
    }
  }, [sent, state.request, state.error]);
  return (
    <section data-testid="variables-section" className="flex flex-col gap-2">
      <div className="flex items-center justify-between text-[12px] text-neutral-300">
        <span>{title}</span>
        {!readOnly && (
          <button
            type="button"
            data-testid="add-variable"
            className="flex items-center gap-1 text-neutral-400 hover:text-neutral-100"
            onClick={() => setAdding((v) => !v)}
          >
            <PlusIcon size={12} /> Variable
          </button>
        )}
      </div>
      {adding && (
        <div data-testid="variable-form" className="grid grid-cols-[1fr_auto] gap-1">
          <input
            data-testid="variable-name"
            aria-label="variable name"
            placeholder="name"
            value={name}
            className={INPUT}
            onChange={(event) => setName(event.target.value)}
          />
          <select
            data-testid="variable-type"
            aria-label="variable type"
            value={ty}
            className={INPUT}
            onChange={(event) => setTy(event.target.value)}
          >
            {TYPES.map((t) => (
              <option key={t} value={t}>
                {t}
              </option>
            ))}
          </select>
          <input
            data-testid="variable-value"
            aria-label="variable value"
            placeholder={ty === "number" ? "0, or =expression" : "value"}
            value={value}
            className={INPUT}
            onChange={(event) => setValue(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter") add();
            }}
          />
          <button
            type="button"
            data-testid="variable-create"
            className="rounded bg-neutral-700 px-2 text-[12px] text-neutral-100"
            onClick={add}
          >
            Add
          </button>
          <FieldNote error={state.error} hint={null} />
        </div>
      )}
      {variables.length > 0 && (
        <div className="grid items-start gap-x-[6px] gap-y-[6px] text-[12px]" style={{ gridTemplateColumns: "52px minmax(0,1fr)" }}>
          {variables.map((variable) => (
            <VariableRow key={variable.name} id={id} variable={variable} readOnly={readOnly} />
          ))}
        </div>
      )}
    </section>
  );
}
