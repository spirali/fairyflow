import { useEffect, useRef } from "react";
import { send } from "../connection/client";
import type { LogLine } from "../connection/store";
import { useEditor } from "../connection/store";

const WARNING = "oklch(0.82 0.11 80)";
const DANGER = "oklch(0.72 0.14 25)";
const BUTTON = { height: 24, padding: "0 10px", fontSize: 11.5 };

function Line({ line }: { line: LogLine }) {
  switch (line.kind) {
    case "command":
      return <div className="text-neutral-200">{`>>> ${line.text}`}</div>;
    case "echo":
      return <div className="text-neutral-500">{`# ${line.text}`}</div>;
    case "result":
      return <div className="text-neutral-500">{line.text}</div>;
    case "output":
      return <div className="text-neutral-300">{line.text}</div>;
    case "error":
      return <div style={{ color: DANGER }}>{line.text}</div>;
    case "warning":
      return <div style={{ color: WARNING }}>{line.text}</div>;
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
  const scroller = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const element = scroller.current!;
    element.scrollTop = element.scrollHeight;
  }, [lines, question]);

  return (
    <div
      ref={scroller}
      data-testid="console-log"
      className="flex min-h-0 flex-1 flex-col overflow-y-auto font-mono text-[11.5px] leading-[1.45] break-words whitespace-pre-wrap"
    >
      <div className="mt-auto">
        {lines.map((line) => (
          <Line key={line.id} line={line} />
        ))}
        {question && <PrologueQuestion path={question} />}
      </div>
    </div>
  );
}
