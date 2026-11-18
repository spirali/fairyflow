import { useEditor } from "../connection/store";
import { register } from "./actions";
import { registerLayoutActions } from "./layoutActions";
import { openProjectFile } from "./ProjectFileEditor";
import { FileCodeIcon, GearSixIcon } from "@phosphor-icons/react";
import { TOOLS } from "./ToolBar";
import { registerKeyActions } from "../timeline/keyActions";
import { registerCopyActions } from "./copyActions";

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
  // Feature 012: the project files open in the editor, under their console names.
  register({
    id: "project.edit",
    consoleName: "project.edit",
    label: "Project settings",
    icon: GearSixIcon,
    enabled: () => true,
    run: () => openProjectFile("settings"),
  });
  register({
    id: "project.edit_prologue",
    consoleName: "project.edit_prologue",
    label: "Edit prologue",
    icon: FileCodeIcon,
    enabled: () => true,
    run: () => openProjectFile("prologue"),
  });
  registerLayoutActions(useEditor.getState);
  registerKeyActions();
  registerCopyActions(useEditor.getState);
}
