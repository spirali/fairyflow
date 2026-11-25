import { DiamondIcon } from "@phosphor-icons/react";
import { useState } from "react";
import type { ComponentView } from "../connection/generated/ComponentView";
import type { ParamView } from "../connection/generated/ParamView";
import { INPUT, inputBorder, useTextCommit } from "./fields/Field";
import { ListField } from "./fields/ListField";
import { paramChange, paramText } from "./paramText";
import { panelEdit } from "./usePanelEdit";

/** A list as the list editor shows it: one item per line. */
function listText(param: ParamView): string {
  try {
    const items = JSON.parse(param.value) as unknown[];
    return items.map((item) => (Array.isArray(item) ? item.join(", ") : String(item))).join("\n");
  } catch {
    return "";
  }
}

function ParamRow({ id, param, readOnly }: { id: string; param: ParamView; readOnly: boolean }) {
  const [focused, setFocused] = useState(false);
  const disabled = readOnly || !param.editable;
  const bound = param.kind === "expr";
  const display = bound && !focused ? (param.text ?? "") : paramText(param);
  const { state, dispatch, text, commit, onKeyDown } = useTextCommit(
    [id],
    (typed) => {
      const change = paramChange(param, typed);
      // A value typed on a keyed parameter keys it at the playhead.
      if (change?.type === "param" && change.action === "set" && param.kind === "keys") {
        return { ...change, action: "key" };
      }
      return change;
    },
    display,
  );
  if (param.type.startsWith("list:")) {
    return (
      <>
        <span className="pt-[6px] text-neutral-400">{param.name}</span>
        <ListField
          testId={`param-field-${param.name}`}
          label={param.name}
          value={listText(param)}
          disabled={disabled}
          onCommit={(typed) => {
            const change = paramChange(param, typed);
            if (change) panelEdit([id], change);
          }}
        />
        <span />
      </>
    );
  }
  const number = param.type === "number" && !bound && !focused;
  return (
    <>
      <span className="flex h-[24px] items-center text-neutral-400" title={param.type}>
        {param.name}
      </span>
      <input
        data-testid={`param-field-${param.name}`}
        data-kind={param.kind}
        aria-label={param.name}
        type={number ? "number" : "text"}
        min={param.min ?? undefined}
        max={param.max ?? undefined}
        value={text}
        disabled={disabled}
        className={`${INPUT} ${inputBorder(state.error, bound ? "bound" : undefined)} ${bound && !focused ? "text-bound" : ""} min-w-0`}
        onFocus={() => setFocused(true)}
        onChange={(event) => {
          let typed = event.target.value;
          // The declared range holds in the field too.
          if (param.type === "number" && !typed.trim().startsWith("=") && typed.trim() !== "") {
            const n = Number(typed);
            if (!Number.isNaN(n) && param.min !== null && n < param.min) typed = String(param.min);
            if (!Number.isNaN(n) && param.max !== null && n > param.max) typed = String(param.max);
          }
          dispatch({ type: "type", text: typed });
        }}
        onBlur={() => {
          commit();
          setFocused(false);
        }}
        onKeyDown={onKeyDown}
      />
      {disabled || bound ? (
        <span />
      ) : (
        <button
          type="button"
          data-testid={`param-key-${param.name}`}
          aria-label={`key ${param.name} here`}
          title={param.kind === "keys" ? `${param.keys} keys · key here` : "Add keyframe here"}
          className={`px-1 ${param.kind === "keys" ? "text-accent-300" : "text-neutral-500"} hover:text-neutral-200`}
          onClick={() => panelEdit([id], { type: "param", action: "key", name: param.name, value: null, text: null })}
        >
          <DiamondIcon size={12} weight={param.kind === "keys" ? "fill" : "regular"} />
        </button>
      )}
    </>
  );
}

/** One row per parameter of a component, in declaration order (feature 023, FR-021). */
export function ParamsSection({ id, view, readOnly }: { id: string; view: ComponentView; readOnly: boolean }) {
  if (view.params.length === 0) return null;
  return (
    <section data-testid="component-params" className="flex flex-col gap-1.5 border-t border-divider pt-2">
      <header className="text-[11px] uppercase tracking-wide text-neutral-500">
        Parameters · <span className="normal-case">{view.generator}</span>
      </header>
      <div className="grid grid-cols-[minmax(60px,auto)_1fr_auto] items-start gap-x-2 gap-y-1 text-[12px]">
        {view.params.map((param) => (
          <ParamRow key={param.name} id={id} param={param} readOnly={readOnly} />
        ))}
      </div>
    </section>
  );
}
