/** Lets other parts of the editor act on the console prompt. */
export const promptControl: {
  /** True when the prompt has focus and contains text. */
  active: () => boolean;
  /** True when the prompt has focus and is not running a command, even when empty. */
  focused: () => boolean;
  /** Takes keyboard focus out of the prompt. */
  blur: () => void;
  insert: (text: string) => void;
  setText: (text: string) => void;
  clear: () => void;
  /** Set from the key that started the run. */
  clearOnSuccess: boolean;
  focus: () => void;
} = {
  active: () => false,
  focused: () => false,
  blur: () => {},
  insert: () => {},
  setText: () => {},
  clear: () => {},
  clearOnSuccess: false,
  focus: () => {},
};
