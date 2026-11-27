import { CaretDownIcon } from "@phosphor-icons/react";
import { DropdownMenu } from "radix-ui";
import { panelEdit } from "../usePanelEdit";
import { FieldNote, INPUT, inputBorder, useTextCommit } from "./Field";
import { parseNumber } from "./format";

/**
 * A style's number or dash pattern (feature 028): typed as it is, or the name of a constant of
 * that type, which the menu lists.
 */
export function RefField({
  targets,
  member,
  value,
  constants,
  state: rowState,
  editable = true,
  problem = null,
}: {
  targets: string[];
  member: string;
  /** A number, lengths such as `12 6`, or a constant's name. */
  value: string;
  constants: string[];
  state?: string;
  editable?: boolean;
  problem?: string | null;
}) {
  const { state, dispatch, text, commit, onKeyDown } = useTextCommit(
    targets,
    (typed) => {
      // A dash pattern stays text: "8" is a list of one length, not a number.
      const number = member === "dash" ? null : parseNumber(typed);
      return { type: "set", member, value: number ?? typed.trim() };
    },
    value,
  );
  const choose = (name: string) =>
    dispatch({ type: "commit", request: panelEdit(targets, { type: "set", member, value: name }) });
  return (
    <div className="flex min-w-0 flex-col gap-[2px]">
      <div className="flex min-w-0 items-center gap-[6px]">
        <input
          data-testid={`field-${member}`}
          aria-label={member}
          readOnly={!editable}
          value={text}
          placeholder={member === "dash" ? "solid" : undefined}
          className={`${INPUT} ${inputBorder(state.error ?? problem, rowState)}`}
          onChange={(event) => dispatch({ type: "type", text: event.target.value })}
          onBlur={commit}
          onKeyDown={onKeyDown}
        />
        {constants.length > 0 && editable && (
          <DropdownMenu.Root>
            <DropdownMenu.Trigger
              data-testid={`constants-${member}`}
              aria-label={`${member} constants`}
              className="grid h-[20px] w-[16px] shrink-0 place-items-center rounded-sm text-neutral-400 hover:bg-neutral-800"
            >
              <CaretDownIcon size={11} />
            </DropdownMenu.Trigger>
            <DropdownMenu.Portal>
              <DropdownMenu.Content
                align="end"
                className="z-50 max-h-[260px] overflow-y-auto rounded-lg bg-surface p-1 text-[12px]"
                style={{ boxShadow: "var(--shadow-lg)" }}
              >
                {constants.map((name) => (
                  <DropdownMenu.Item
                    key={name}
                    data-testid={`constant-entry-${name}`}
                    onSelect={() => choose(name)}
                    className="cursor-default rounded-sm px-2 py-1 font-mono text-neutral-200 outline-none data-[highlighted]:bg-neutral-800"
                  >
                    {name}
                  </DropdownMenu.Item>
                ))}
              </DropdownMenu.Content>
            </DropdownMenu.Portal>
          </DropdownMenu.Root>
        )}
      </div>
      <FieldNote error={state.error ?? problem} hint={null} />
    </div>
  );
}
