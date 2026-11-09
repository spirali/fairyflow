/** Lets keyboard shortcuts start an inline rename in a list. */
export const renameRegistry: {
  element: (id: string) => void;
  scene: (id: string) => void;
} = { element: () => {}, scene: () => {} };
