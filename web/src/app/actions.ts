import type { Icon } from "@phosphor-icons/react";
import { type EditorState, useEditor } from "../connection/store";

/** One entry of the command palette and menus, named as the console names it (R-14). */
export interface Action {
  id: string;
  /** The console name, such as `grid()`; palette names match console names. */
  consoleName: string;
  label: string;
  icon: Icon;
  shortcut?: string;
  /** `true`, or the reason it can't run now. */
  enabled(state: EditorState): true | string;
  run(): void;
}

const registry = new Map<string, Action>();
const listeners = new Set<() => void>();

/** Adds or replaces an action. Later features add theirs the same way. */
export function register(action: Action): void {
  registry.set(action.id, action);
  for (const listener of listeners) listener();
}

export function actions(): Action[] {
  return [...registry.values()];
}

export function onActionsChanged(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/** Runs an action if it is enabled; returns why not otherwise. */
export function runAction(id: string): true | string {
  const action = registry.get(id);
  if (!action) return `no action ${id}`;
  const enabled = action.enabled(useEditor.getState());
  if (enabled === true) action.run();
  return enabled;
}

/** The text an entry is found by: its console name and its label. */
export function searchText(action: Action): string {
  return `${action.consoleName} ${action.label}`;
}
