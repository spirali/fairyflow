import { useEffect } from "react";
import { useEditor } from "../connection/store";
import { promptControl } from "../console/promptControl";

/** Whether Ctrl is held right now. */
let ctrlDown = false;

function set(value: boolean) {
  if (useEditor.getState().ctrlPick !== value) useEditor.setState({ ctrlPick: value });
}

/** Called when the console prompt gains or loses focus. */
export function setCtrlPickFromFocus(focused: boolean) {
  set(focused && ctrlDown);
}

/**
 * Tracks the Ctrl key for the slide's crosshair: while Ctrl is held and the console prompt has
 * focus, a click on the slide inserts a name, so the cursor says so.
 */
export function useCtrlPick() {
  useEffect(() => {
    const release = () => {
      ctrlDown = false;
      set(false);
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Control") return;
      ctrlDown = true;
      set(promptControl.focused());
    };
    const onKeyUp = (event: KeyboardEvent) => {
      if (event.key === "Control") release();
    };
    const onVisibility = () => {
      if (document.visibilityState === "hidden") release();
    };
    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("keyup", onKeyUp);
    window.addEventListener("blur", release);
    document.addEventListener("visibilitychange", onVisibility);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("keyup", onKeyUp);
      window.removeEventListener("blur", release);
      document.removeEventListener("visibilitychange", onVisibility);
    };
  }, []);
}
