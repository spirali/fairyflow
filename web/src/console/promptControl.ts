/** Lets other parts of the editor act on the console prompt. */
export const promptControl: {
  /** True when the prompt has focus and contains text. */
  active: () => boolean;
  insert: (text: string) => void;
  setText: (text: string) => void;
  clear: () => void;
  newLine: () => void;
  focus: () => void;
} = {
  active: () => false,
  insert: () => {},
  setText: () => {},
  clear: () => {},
  newLine: () => {},
  focus: () => {},
};
