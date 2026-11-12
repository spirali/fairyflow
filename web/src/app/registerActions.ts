import { useEditor } from "../connection/store";
import { register } from "./actions";
import { registerLayoutActions } from "./layoutActions";
import { TOOLS } from "./ToolBar";

/** The actions feature 010 adds to the palette. Stories add more here. */
export function registerActions(): void {
  for (const { tool, label, icon, key, consoleName } of TOOLS) {
    register({
      id: `tool.${tool}`,
      consoleName,
      label: tool === "select" ? "Select" : `${label} tool`,
      icon,
      shortcut: key,
      enabled: () => true,
      run: () => useEditor.getState().setTool(tool),
    });
  }
  registerLayoutActions(useEditor.getState);
}
