import { useEffect, useRef, useState } from "react";
import { send } from "../connection/client";
import type { LogLine } from "../connection/store";
import { ProgramQuestionContent } from "../app/ProgramQuestion";
import { useEditor } from "../connection/store";

const WARNING = "oklch(0.82 0.11 80)";
const DANGER = "oklch(0.72 0.14 25)";
const COLLAPSED_LINES = 5;
const BUTTON = { height: 24, padding: "0 10px", fontSize: 11.5 };

/** A cell that was run. The band extends into the panel's padding, so its text
 * lines up exactly with the output around it. */
function RunCell({ text }: { text: string }) {
  const [expanded, setExpanded] = useState(false);
  const lines = text.split("\n");
  const hidden = lines.length - COLLAPSED_LINES;
  const shown = hidden > 0 && !expanded ? lines.slice(0, COLLAPSED_LINES).join("\n") : text;
  const toggle = "block cursor-pointer text-neutral-500 hover:underline";
  return (
    <div data-kind="command" className="-mx-[10px] mt-[2px] bg-bg px-[10px] text-neutral-100">
      <div>{shown}</div>
      {hidden > 0 && (
        <button className={toggle} onClick={() => setExpanded(!expanded)}>
          {expanded ? "Show less" : `… ${hidden} more lines`}
        </button>
      )}
    </div>
  );
}

function Line({ line }: { line: LogLine }) {
  switch (line.kind) {
    case "command":
      return <RunCell text={line.text} />;
    case "echo":
      return <div data-kind="echo" className="text-neutral-500">{`# ${line.text}`}</div>;
    case "result":
      return (
        <div data-kind="result" className="text-neutral-500">
          {line.text}
        </div>
      );
    case "output":
      return (
        <div data-kind="output" className="text-neutral-300">
          {line.text}
        </div>
      );
    case "error":
      return (
        <div data-kind="error" style={{ color: DANGER }}>
          {line.text}
        </div>
      );
    case "warning":
      return (
        <div data-kind="warning" style={{ color: WARNING }}>
          {line.text}
        </div>
      );
  }
}

function PrologueQuestion({ path }: { path: string }) {
  const answer = (approve: boolean) => {
    send({ type: "prologue_answer", approve });
    useEditor.setState({ prologueQuestion: null });
  };
  return (
    <div className="mt-1" data-testid="prologue-question" style={{ color: WARNING }}>
      <div>This project has a prologue.py that runs Python code.</div>
      <div className="text-neutral-500">{path}</div>
      <div className="mt-1 flex gap-2 font-sans">
        <button className="btn btn-primary" style={BUTTON} onClick={() => answer(true)}>
          Run
        </button>
        <button className="btn btn-secondary" style={BUTTON} onClick={() => answer(false)}>
          Don't run
        </button>
      </div>
    </div>
  );
}

export function ConsoleLog() {
  const lines = useEditor((s) => s.consoleLog);
  const question = useEditor((s) => s.prologueQuestion);
  const programQuestion = useEditor((s) =>
    s.programQuestion?.origin === "console" ? s.programQuestion : null,
  );
  const scroller = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const element = scroller.current!;
    element.scrollTop = element.scrollHeight;
  }, [lines, question, programQuestion]);

  return (
    <div
      ref={scroller}
      data-testid="console-log"
      className="-mx-[10px] flex min-h-[60px] flex-1 flex-col overflow-y-auto px-[10px] font-mono text-[11.5px] leading-[1.45] break-words whitespace-pre-wrap"
    >
      <div className="mt-auto">
        {lines.map((line) => (
          <Line key={line.id} line={line} />
        ))}
        {question && <PrologueQuestion path={question} />}
        {programQuestion && (
          <div className="mt-1 font-sans" style={{ color: WARNING }}>
            <ProgramQuestionContent question={programQuestion} />
          </div>
        )}
      </div>
    </div>
  );
}
