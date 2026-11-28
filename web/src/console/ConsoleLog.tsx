import { useEffect, useRef, useState } from "react";
import { send } from "../connection/client";
import type { LogLine, TrustQuestionState } from "../connection/store";
import { ProgramQuestionContent } from "../app/ProgramQuestion";
import { useEditor } from "../connection/store";
import { CodeLink, LinkedText } from "../app/codeLinks";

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
          <LinkedText text={line.text} locations={line.locations} />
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

function TrustQuestion({ question }: { question: TrustQuestionState }) {
  const answer = (trust: boolean) => {
    send({ type: "trust_answer", trust });
    useEditor.setState({ trustQuestion: null });
  };
  const changed = question.changes.length > 0;
  return (
    <div className="mt-1" data-testid="trust-question" style={{ color: WARNING }}>
      <div>
        {changed
          ? "This project's Python files changed since it was last open here. Trust and run them?"
          : "This project has Python code. Trust this folder and run it?"}
      </div>
      <div className="text-neutral-500">{question.folder}</div>
      {changed && (
        <ul data-testid="trust-changes" className="m-0 list-none p-0">
          {question.changes.map(({ file, change }) => (
            <li key={file} className="text-neutral-200">
              {change}: {file}
            </li>
          ))}
        </ul>
      )}
      <div data-testid="trust-files" className="text-neutral-500">
        {question.files.map((file) => (
          <div key={file}>{file}</div>
        ))}
      </div>
      <div className="mt-1 flex gap-2 font-sans">
        <button className="btn btn-primary" style={BUTTON} onClick={() => answer(true)}>
          Trust and run
        </button>
        <button className="btn btn-secondary" style={BUTTON} onClick={() => answer(false)}>
          Don't run
        </button>
      </div>
    </div>
  );
}

/** Shown until a load succeeds again (FR-005). */
function FailedHeader() {
  const status = useEditor((s) => s.codeStatus);
  if (status?.state !== "failed") return null;
  return (
    <div data-testid="code-failed" className="font-sans text-[11.5px]" style={{ color: DANGER }}>
      prologue.py failed to load: using the last working version
      {status.location && (
        <>
          {" · "}
          <CodeLink location={status.location}>
            {status.location.file}:{status.location.line}
          </CodeLink>
        </>
      )}
    </div>
  );
}

export function ConsoleLog() {
  const lines = useEditor((s) => s.consoleLog);
  const question = useEditor((s) => s.trustQuestion);
  const programQuestion = useEditor((s) =>
    s.programQuestion?.origin === "console" ? s.programQuestion : null,
  );
  const scroller = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const element = scroller.current!;
    element.scrollTop = element.scrollHeight;
  }, [lines, question, programQuestion]);

  return (
    <>
      <FailedHeader />
      <div
        ref={scroller}
        data-testid="console-log"
        className="-mx-[10px] flex min-h-[60px] flex-1 flex-col overflow-y-auto px-[10px] font-mono text-[11.5px] leading-[1.45] break-words whitespace-pre-wrap"
      >
        <div className="mt-auto">
          {lines.map((line) => (
            <Line key={line.id} line={line} />
          ))}
          {question && <TrustQuestion question={question} />}
          {programQuestion && (
            <div className="mt-1 font-sans" style={{ color: WARNING }}>
              <ProgramQuestionContent question={programQuestion} />
            </div>
          )}
        </div>
      </div>
    </>
  );
}
