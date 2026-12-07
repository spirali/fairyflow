import { Fragment, useState } from "react";
import type { ComponentView } from "../connection/generated/ComponentView";
import type { ParamView } from "../connection/generated/ParamView";
import { focusInput, INPUT, inputBorder, useTextCommit } from "./fields/Field";
import { ListField } from "./fields/ListField";
import { LabelMenu } from "./LabelMenu";
import { choiceOptions, paramActions, paramChange, paramText } from "./paramText";
import { SourceGlyph } from "./SourceGlyph";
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

/** The carry under a parameter's value, spanning the label and value columns. */
function CarryLine({ param }: { param: ParamView }) {
  if (param.carry === null) return null;
  return (
    <>
      <span />
      <span />
      <span
        data-testid={`param-carry-${param.name}`}
        className="truncate text-[11px] text-bound"
        title="Carried from the previous segment"
      >
        ⤺ {param.carry}
      </span>
    </>
  );
}

function ParamRow({ id, param, readOnly }: { id: string; param: ParamView; readOnly: boolean }) {
  const [focused, setFocused] = useState(false);
  const disabled = readOnly || !param.editable;
  const bound = param.kind === "expr";
  const display = bound && !focused ? (param.text ?? "") : paramText(param);
  // A plain assignment: the console keys it, as it keys a property, when recording or keyed.
  const { state, dispatch, text, commit, onKeyDown } = useTextCommit(
    [id],
    (typed) => paramChange(param, typed),
    display,
  );
  if (param.type.startsWith("list:")) {
    return (
      <>
        <span />
        <span className="truncate pt-[6px] text-neutral-400" title={param.name}>
          {param.name}
        </span>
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
      </>
    );
  }
  if (param.choices.length > 0 && !bound) {
    return (
      <>
        <span className="pt-[6px]">
          <SourceGlyph source={param.source} id={null} member={`param-${param.name}`} />
        </span>
        <ParamName id={id} param={param} disabled={disabled} />
        <select
          data-testid={`param-field-${param.name}`}
          data-kind={param.kind}
          aria-label={param.name}
          value={paramText(param)}
          disabled={disabled}
          className={`${INPUT} ${param.invalid_choice ? "border-red-500" : ""} min-w-0`}
          onChange={(event) => {
            const change = paramChange(param, event.target.value);
            if (change) panelEdit([id], change);
          }}
        >
          {choiceOptions(param).map((option) => (
            <option key={option.value} value={option.value} disabled={option.disabled}>
              {option.label}
            </option>
          ))}
        </select>
        <CarryLine param={param} />
      </>
    );
  }
  const number = param.type === "number" && !bound && !focused;
  return (
    <>
      <span className="pt-[6px]">
        <SourceGlyph source={param.source} id={null} member={`param-${param.name}`} />
      </span>
      <ParamName id={id} param={param} disabled={disabled} />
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
      <CarryLine param={param} />
    </>
  );
}

/** A parameter's name; a click opens its menu, as a variable's name does (feature 019). */
function ParamName({ id, param, disabled }: { id: string; param: ParamView; disabled: boolean }) {
  const items = paramActions(param, disabled);
  const field = `param-field-${param.name}`;
  const name = (
    <span
      data-testid={`param-name-${param.name}`}
      className={`flex h-[24px] items-center truncate text-neutral-400 ${items.length > 0 ? "cursor-pointer hover:underline" : ""}`}
      title={`${param.name}: ${param.type}`}
    >
      {param.name}
    </span>
  );
  return (
    <LabelMenu
      trigger={name}
      testId={(item) => `param-menu-${item}-${param.name}`}
      items={items.map((item) => ({
        id: item.id,
        label: item.label,
        disabled: item.disabled,
        title: item.title,
        run: item.change ? () => panelEdit([id], item.change!) : undefined,
        afterClose: item.change
          ? undefined
          : () => {
              // Focusing turns a number field into a text one, which can then take the `=`.
              focusInput(field);
              if (item.focus) requestAnimationFrame(() => focusInput(field, item.focus));
            },
      }))}
    />
  );
}

/** The values the generator reported, read-only, after the parameters (feature 035). */
function OutputsBlock({ view }: { view: ComponentView }) {
  if (view.outputs.length === 0) return null;
  return (
    <section data-testid="component-outputs" className="flex flex-col gap-1.5">
      <header className="text-[11px] uppercase tracking-wide text-neutral-500">Outputs</header>
      <div
        className="grid items-start gap-x-[6px] gap-y-[2px] text-[12px]"
        style={{ gridTemplateColumns: "12px minmax(52px,auto) minmax(0,1fr)" }}
      >
        {view.outputs.map((output) => (
          <Fragment key={output.name}>
            <span />
            <span className="truncate text-neutral-400" title={output.name}>
              {output.name}
            </span>
            <span data-testid={`output-${output.name}`} className="truncate text-neutral-200">
              {output.value}
            </span>
          </Fragment>
        ))}
      </div>
    </section>
  );
}

/** One row per parameter of a component, in declaration order (feature 023, FR-021). */
export function ParamsSection({ id, view, readOnly }: { id: string; view: ComponentView; readOnly: boolean }) {
  if (view.params.length === 0) {
    return (
      <>
        <p data-testid="component-no-params" className="m-0 text-[12px] text-neutral-500">
          <span className="text-neutral-300">{view.generator}</span> has no parameters.
        </p>
        <OutputsBlock view={view} />
      </>
    );
  }
  return (
    <>
      <section data-testid="component-params" className="flex flex-col gap-1.5">
        <header className="text-[11px] uppercase tracking-wide text-neutral-500">
          Parameters · <span className="normal-case">{view.generator}</span>
        </header>
        {/* The columns of a property row (PropertyGrid): glyph, label, value. */}
        <div
          className="grid items-start gap-x-[6px] gap-y-[6px] text-[12px]"
          style={{ gridTemplateColumns: "12px minmax(52px,auto) minmax(0,1fr)" }}
        >
          {view.params.map((param) => (
            <ParamRow key={param.name} id={id} param={param} readOnly={readOnly} />
          ))}
        </div>
      </section>
      <OutputsBlock view={view} />
    </>
  );
}
