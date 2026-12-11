import type { FileStatusRow } from "../connection/generated/FileStatusRow";

const SECOND = 1000;
const MINUTE = 60 * SECOND;
const HOUR = 60 * MINUTE;

/** "↻ reloaded 2s ago", by the second for a minute, then by the minute, and nothing after an hour. */
export function reloadedText(reloadedAtMs: number | null, nowMs: number): string | null {
  if (reloadedAtMs === null) return null;
  const age = Math.max(0, nowMs - reloadedAtMs);
  if (age >= HOUR) return null;
  if (age < MINUTE) return `↻ reloaded ${Math.floor(age / SECOND)}s ago`;
  return `↻ reloaded ${Math.floor(age / MINUTE)}m ago`;
}

/** How long until `reloadedText` changes, or null when it no longer will. */
export function nextTick(reloadedAtMs: number | null, nowMs: number): number | null {
  if (reloadedAtMs === null) return null;
  const age = Math.max(0, nowMs - reloadedAtMs);
  if (age >= HOUR) return null;
  const step = age < MINUTE ? SECOND : MINUTE;
  return step - (age % step);
}

/** The program name shown to the author, from the configured command. */
export function programLabel(program: string): string {
  const base = program.split("/").pop() ?? program;
  return base.charAt(0).toUpperCase() + base.slice(1);
}

/** "Editing in Krita" while the program the editor started is running. */
export function statusText(file: FileStatusRow): string | null {
  return file.program ? `Editing in ${programLabel(file.program)}` : null;
}

export function fileName(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}
