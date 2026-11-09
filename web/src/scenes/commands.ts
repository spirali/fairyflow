import { send } from "../connection/client";

/** Set when a command will add a scene that the user should name next. */
export const pendingName = { expected: false };

export function addScene(): void {
  pendingName.expected = true;
  send({ type: "add_scene" });
}

export function duplicateScene(id: string, withHistory = false): void {
  pendingName.expected = true;
  send({ type: "duplicate_scene", id, with_history: withHistory });
}
