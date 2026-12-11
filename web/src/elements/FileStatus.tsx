import { useEffect, useState } from "react";
import type { FileStatusRow } from "../connection/generated/FileStatusRow";
import { useEditor } from "../connection/store";
import { nextTick, reloadedText, statusText } from "./fileStatusText";

export const DANGER = "oklch(0.72 0.14 25)";

/** The current time, updated whenever the reload text would change. */
function useReloadedText(reloadedAtMs: number | null): string | null {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const wait = nextTick(reloadedAtMs, now);
    if (wait === null) return;
    const timer = setTimeout(() => setNow(Date.now()), wait);
    return () => clearTimeout(timer);
  }, [reloadedAtMs, now]);
  return reloadedText(reloadedAtMs, now);
}

export function useFileStatus(path: string | null): FileStatusRow | null {
  return useEditor((s) => (path ? (s.files[path] ?? null) : null));
}

/** "● Editing in Krita · ↻ reloaded 2s ago", in the image's Properties. */
export function FileStatusText({ file }: { file: FileStatusRow }) {
  const reloaded = useReloadedText(file.reloaded_at_ms);
  const editing = statusText(file);
  if (!editing && !reloaded) return null;
  return (
    <span data-file-status className="min-w-0 truncate text-[11px] text-neutral-400">
      {editing && <span className="text-accent">● </span>}
      {editing}
      {editing && reloaded && " · "}
      {reloaded && <span className="text-neutral-500">{reloaded}</span>}
    </span>
  );
}

/** Whether a file has anything to show: opened or reloaded this session, or a problem. */
export function hasStatus(file: FileStatusRow | null): file is FileStatusRow {
  return file !== null && (file.opened || file.reloaded_at_ms !== null || file.problem !== null);
}
