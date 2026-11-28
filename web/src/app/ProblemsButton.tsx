import { WarningIcon } from "@phosphor-icons/react";
import { Popover } from "radix-ui";
import { send } from "../connection/client";
import type { Problem } from "../connection/generated/Problem";
import { useEditor } from "../connection/store";
import { CodeLink } from "./codeLinks";

const AMBER = "oklch(0.82 0.11 80)";

function goTo(problem: Problem) {
  if (!problem.element) return;
  if (problem.scene && problem.scene !== useEditor.getState().currentScene) {
    send({ type: "open_scene", id: problem.scene });
  }
  send({ type: "select", ids: [problem.element] });
}

/** The top bar's problem count, listing each problem when clicked. */
export function ProblemsButton() {
  const problems = useEditor((s) => s.problems);
  const count = problems.length;
  return (
    <Popover.Root>
      <Popover.Trigger asChild>
        <button
          data-testid="problems-button"
          title={count ? `${count} problem${count === 1 ? "" : "s"}` : "No problems"}
          className="flex h-[28px] items-center gap-1 rounded-sm px-2 hover:bg-neutral-800"
          style={{ color: count ? AMBER : "var(--color-neutral-500)" }}
        >
          <WarningIcon size={14} />
          {count > 0 && <span data-testid="problem-count">{count}</span>}
        </button>
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content
          side="bottom"
          align="end"
          sideOffset={6}
          data-testid="problem-list"
          className="z-50 flex max-w-[360px] flex-col gap-1 rounded-lg bg-surface p-2 text-[11.5px]"
          style={{ boxShadow: "var(--shadow-md)" }}
        >
          {count === 0 && <span className="text-neutral-500">No problems</span>}
          {problems.map((problem, index) => (
            <div key={index} className="flex flex-col items-start">
              <Popover.Close asChild>
                <button
                  data-problem
                  disabled={!problem.element}
                  onClick={() => goTo(problem)}
                  className="self-stretch rounded-sm px-2 py-1 text-left enabled:hover:bg-neutral-800"
                  style={{ color: AMBER }}
                >
                  {problem.text}
                </button>
              </Popover.Close>
              {problem.location && (
                <span className="px-2 text-neutral-300">
                  <CodeLink location={problem.location}>
                    {problem.location.file}:{problem.location.line}
                  </CodeLink>
                </span>
              )}
            </div>
          ))}
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
}
