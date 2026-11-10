import { Popover } from "radix-ui";
import { type RefObject, useMemo } from "react";
import { send } from "../connection/client";
import { type ProgramQuestion as Question, useEditor } from "../connection/store";

const BUTTON = { height: 24, padding: "0 10px", fontSize: 11.5 };

function answer(question: Question, allow: boolean) {
  send({ type: "confirm_program_answer", request: question.request, allow });
  useEditor.setState({ programQuestion: null });
}

/** "This project opens .svg files with: …", with Allow and Cancel, per the accepted design. */
export function ProgramQuestionContent({ question }: { question: Question }) {
  return (
    <div data-testid="confirm-program" className="flex flex-col gap-2">
      <div>This project opens .{question.extension} files with:</div>
      <code
        data-testid="confirm-program-command"
        className="rounded-sm bg-bg px-2 py-1 font-mono text-[11.5px] text-neutral-100"
      >
        {question.program.join(" ")}
      </code>
      <div>Allow this program?</div>
      <div className="flex gap-2 font-sans">
        <button className="btn btn-primary" style={BUTTON} onClick={() => answer(question, true)}>
          Allow
        </button>
        <button
          className="btn btn-secondary"
          style={BUTTON}
          onClick={() => answer(question, false)}
        >
          Cancel
        </button>
      </div>
    </div>
  );
}

type Measurable = { getBoundingClientRect(): DOMRect };

/** The question next to the element it is about, for opening from the canvas or Properties. */
export function ProgramQuestionPopover() {
  const question = useEditor((s) => (s.programQuestion?.origin === "element" ? s.programQuestion : null));
  const anchor = useMemo<RefObject<Measurable>>(
    () => ({
      current: {
        getBoundingClientRect: () => {
          if (!question) return new DOMRect();
          const selector = question.bounds
            ? "[data-message-anchor]"
            : `[data-element-row="${CSS.escape(question.id ?? "")}"]`;
          return document.querySelector(selector)?.getBoundingClientRect() ?? new DOMRect();
        },
      },
    }),
    [question],
  );
  if (!question) return null;
  return (
    <Popover.Root open onOpenChange={(open) => !open && answer(question, false)}>
      <Popover.Anchor virtualRef={anchor} />
      <Popover.Portal>
        <Popover.Content
          side="bottom"
          align="start"
          sideOffset={6}
          // Escape cancels; clicking elsewhere leaves the question open.
          onPointerDownOutside={(event) => event.preventDefault()}
          className="z-50 max-w-[360px] rounded-lg bg-surface px-3 py-2 text-[11.5px] text-neutral-200"
          style={{ boxShadow: "var(--shadow-md)" }}
        >
          <ProgramQuestionContent question={question} />
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
}
