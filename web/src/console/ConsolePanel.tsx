import { ClockCounterClockwiseIcon, TerminalWindowIcon } from "@phosphor-icons/react";
import { useState } from "react";
import { useEditor } from "../connection/store";
import { ConsoleLog } from "./ConsoleLog";
import { ConsolePrompt } from "./ConsolePrompt";
import { HistoryOverlay } from "./HistoryOverlay";

// Inline, because the design system's button class outranks utility classes.
export const SMALL_BUTTON = { height: 22, padding: "0 8px", fontSize: 11 };

export function ConsolePanel() {
  const [historyOpen, setHistoryOpen] = useState(false);
  const sceneName = useEditor((s) => s.scenes.find((x) => x.id === s.currentScene)?.name ?? "");

  return (
    <section
      data-testid="console"
      data-docs-region="console"
      className="relative flex min-h-0 min-w-0 flex-col gap-[6px] bg-surface p-[10px]"
    >
      <header className="flex items-center gap-2">
        <TerminalWindowIcon size={14} className="text-neutral-400" />
        <span className="text-neutral-100">Console · {sceneName}</span>
        <button
          className="btn btn-secondary ml-auto flex items-center gap-1"
          style={SMALL_BUTTON}
          onClick={() => setHistoryOpen(true)}
        >
          <ClockCounterClockwiseIcon size={12} /> History
          <span className="font-mono text-[10.5px] text-neutral-500">Ctrl R</span>
        </button>
      </header>
      <ConsoleLog />
      <ConsolePrompt openHistory={() => setHistoryOpen(true)} />
      {historyOpen && <HistoryOverlay close={() => setHistoryOpen(false)} />}
    </section>
  );
}
