import { useEffect, useReducer, useRef } from "react";
import { send } from "../connection/client";
import type { Change } from "../connection/generated/Change";
import type { EditValue } from "../connection/generated/EditValue";
import { type PanelOutcome, useEditor } from "../connection/store";
import { addressed } from "./targets";

let nextRequest = 1;

/** A fresh request number for a change answered by `property_applied` / `property_error`. */
export function newRequest(): number {
  return nextRequest++;
}

/** Sends a panel change; the server runs it as a console command (research R-01). */
export function panelEdit(targets: string[], change: Change): number {
  const request = nextRequest++;
  // Sent first: the store update re-renders, and the change should not wait for it.
  send({ type: "panel_edit", request, ...addressed(targets), change });
  useEditor.setState((s) => ({
    panelOutcomes: { ...s.panelOutcomes, [request]: { status: "pending" } },
  }));
  return request;
}

/** Text being edited in one field, the change it is waiting for, and its error. */
export interface FieldState {
  /** The author's text while editing; `null` shows the server's value. */
  text: string | null;
  request: number | null;
  error: string | null;
}

export type FieldEvent =
  | { type: "type"; text: string }
  | { type: "commit"; request: number }
  | { type: "escape" }
  | { type: "outcome"; request: number; outcome: PanelOutcome };

export const IDLE: FieldState = { text: null, request: null, error: null };

/**
 * The field's state machine (data-model "State transitions"): server updates never replace the
 * author's text while editing; a refusal keeps it with the console's message; Escape restores
 * the current value.
 */
export function fieldReducer(state: FieldState, event: FieldEvent): FieldState {
  switch (event.type) {
    case "type":
      return { text: event.text, request: state.request, error: null };
    case "commit":
      return { ...state, request: event.request, error: null };
    case "escape":
      return IDLE;
    case "outcome":
      if (event.request !== state.request) return state;
      if (event.outcome.status === "applied") return IDLE;
      if (event.outcome.status === "error")
        return { text: state.text, request: null, error: event.outcome.text };
      return state;
  }
}

/** A field's state, following the outcome of the change it sent. */
export function useField() {
  const [state, dispatch] = useReducer(fieldReducer, IDLE);
  const outcome = useEditor((s) => (state.request === null ? null : s.panelOutcomes[state.request]));
  useEffect(() => {
    if (state.request !== null && outcome && outcome.status !== "pending") {
      dispatch({ type: "outcome", request: state.request, outcome });
    }
  }, [outcome, state.request]);
  return [state, dispatch] as const;
}

/**
 * Live preview of one property: a label drag, held arrow keys, or a color picker (R-02).
 * The preview changes nothing; `end` runs the last value as one console command.
 */
export function useGesture(targets: string[], member: string, onRequest?: (request: number) => void) {
  const active = useRef(false);
  const ended = useRef<ReturnType<typeof setTimeout> | null>(null);
  const begin = () => {
    if (ended.current) {
      clearTimeout(ended.current);
      ended.current = null;
    }
    if (!active.current) {
      active.current = true;
      send({ type: "panel_gesture_begin", ...addressed(targets), member });
    }
  };
  const update = (value: EditValue) => {
    begin();
    send({ type: "panel_gesture_update", value });
  };
  const end = () => {
    if (ended.current) {
      clearTimeout(ended.current);
      ended.current = null;
    }
    if (!active.current) return;
    active.current = false;
    const request = nextRequest++;
    useEditor.setState((s) => ({
      panelOutcomes: { ...s.panelOutcomes, [request]: { status: "pending" } },
    }));
    send({ type: "panel_gesture_end", request });
    onRequest?.(request);
  };
  /** Ends after a pause, so a run of key presses is one undo step. */
  const endSoon = (ms = 400) => {
    if (ended.current) clearTimeout(ended.current);
    ended.current = setTimeout(end, ms);
  };
  const cancel = () => {
    if (!active.current) return;
    active.current = false;
    send({ type: "panel_gesture_cancel" });
  };
  return { begin, update, end, endSoon, cancel, active };
}
