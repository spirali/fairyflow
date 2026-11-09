import { Fzf } from "fzf";
import { type KeyboardEvent, useEffect, useMemo, useRef, useState } from "react";
import { requestHistory } from "../connection/client";
import { promptControl } from "./promptControl";

const SHOWN = 50;

/** Fuzzy search over the current scene's commands. Choosing one never runs it. */
export function HistoryOverlay({ close }: { close: () => void }) {
  const [entries, setEntries] = useState<string[]>([]);
  const [query, setQuery] = useState("");
  const [index, setIndex] = useState(0);
  const input = useRef<HTMLInputElement>(null);

  useEffect(() => {
    input.current?.focus();
    void requestHistory().then((oldestFirst) => setEntries([...oldestFirst].reverse()));
  }, []);

  const finder = useMemo(() => new Fzf(entries, { limit: SHOWN }), [entries]);
  const results = useMemo(
    () => (query === "" ? entries.slice(0, SHOWN) : finder.find(query).map((r) => r.item)),
    [entries, finder, query],
  );

  const finish = () => {
    close();
    promptControl.focus();
  };

  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    const older = () => setIndex((i) => Math.min(i + 1, results.length - 1));
    if (event.key === "ArrowDown") older();
    else if (event.key === "r" && (event.ctrlKey || event.metaKey)) older();
    else if (event.key === "ArrowUp") setIndex((i) => Math.max(i - 1, 0));
    else if (event.key === "Enter") {
      if (results[index] !== undefined) promptControl.setText(results[index]);
      finish();
    } else if (event.key === "Escape") finish();
    else return;
    event.preventDefault();
  };

  return (
    <div
      data-testid="history-overlay"
      className="absolute right-[10px] bottom-[46px] left-[10px] z-30 rounded-lg bg-surface p-2"
      style={{ boxShadow: "var(--shadow-lg)" }}
    >
      <input
        ref={input}
        aria-label="Search history"
        value={query}
        onChange={(event) => {
          setQuery(event.target.value);
          setIndex(0);
        }}
        onKeyDown={onKeyDown}
        onBlur={close}
        placeholder="Search this scene's commands"
        className="mb-1 h-[24px] w-full rounded-sm border border-divider bg-bg px-[6px] font-mono text-[11.5px] text-neutral-100 outline-none"
      />
      <ul
        data-testid="history-results"
        className="m-0 max-h-[150px] list-none overflow-y-auto p-0 font-mono text-[11.5px]"
      >
        {results.map((text, position) => (
          <li
            key={`${position}-${text}`}
            data-selected={position === index || undefined}
            className={`truncate rounded-sm px-[6px] py-[1px] ${
              position === index ? "bg-accent-800 text-accent-100" : "text-neutral-300"
            }`}
          >
            {text}
          </li>
        ))}
      </ul>
    </div>
  );
}
