import { useEditor } from "../connection/store";
import { register } from "./actions";
import { registerLayoutActions } from "./layoutActions";
import { openProjectFile } from "./ProjectFileEditor";
import {
  ArrowsClockwiseIcon,
  CodeBlockIcon,
  FileCodeIcon,
  FilePdfIcon,
  GearSixIcon,
  LinkBreakIcon,
  PackageIcon,
  PencilSimpleIcon,
  PlusIcon,
  ShieldCheckIcon,
  ShieldSlashIcon,
  TrashIcon,
} from "@phosphor-icons/react";
import { send } from "../connection/client";
import { panelEdit } from "../properties/usePanelEdit";
import { TOOLS } from "./ToolBar";
import { registerKeyActions } from "../timeline/keyActions";
import { registerCopyActions } from "./copyActions";
import { registerStyleActions } from "../properties/styleCommands";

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
  register({
    id: "project.setup_code_editor",
    consoleName: "project.setup_code_editor",
    label: "Set up code editor",
    icon: CodeBlockIcon,
    enabled: () => true,
    run: () => send({ type: "console_run", text: "project.setup_code_editor()" }),
  });
  // Feature 029: trust is about this computer, not the document, so it has no console command.
  register({
    id: "project.trust",
    consoleName: "",
    label: "Trust project code",
    icon: ShieldCheckIcon,
    enabled: (state) =>
      state.codeStatus?.state === "untrusted" || state.codeStatus?.state === "none"
        ? true
        : "The project's code is trusted.",
    run: () => send({ type: "trust_project" }),
  });
  register({
    id: "project.withdraw_trust",
    consoleName: "",
    label: "Stop trusting project code",
    icon: ShieldSlashIcon,
    enabled: (state) =>
      state.codeStatus?.state === "untrusted" ? "The project's code is not trusted." : true,
    run: () => send({ type: "withdraw_trust" }),
  });
  // Feature 014: the exports run in the console, so the command is echoed as typed.
  for (const [name, label, icon] of [
    ["export_package", "Export package", PackageIcon],
    ["export_pdf", "Export PDF", FilePdfIcon],
  ] as const) {
    register({
      id: name,
      consoleName: name,
      label,
      icon,
      enabled: () => true,
      run: () => send({ type: "console_run", text: `${name}()` }),
    });
  }
  // Feature 023: generate a component again with the current code, or every stale one.
  register({
    id: "component.regenerate",
    consoleName: "regenerate()",
    label: "Regenerate",
    icon: ArrowsClockwiseIcon,
    enabled: (state) => {
      const component = state.panel?.single?.component;
      if (!component) return "Select a component.";
      return component.available ? true : (component.note ?? "Its generator is not registered.");
    },
    run: () => {
      const component = useEditor.getState().panel?.single?.component;
      if (component) send({ type: "console_run", text: `${component.console_name}.regenerate()` });
    },
  });
  register({
    id: "component.update_stale",
    consoleName: "ff.update_stale()",
    label: "Update stale components",
    icon: ArrowsClockwiseIcon,
    enabled: () => true,
    run: () => send({ type: "console_run", text: "ff.update_stale()" }),
  });
  // Feature 017: replaces every expression of the selected element by the value it gives now.
  register({
    id: "unbind",
    consoleName: "unbind()",
    label: "Unbind expressions",
    icon: LinkBreakIcon,
    enabled: (state) => {
      const single = state.panel?.single;
      if (!single) return "Select one element.";
      return single.rows.some((row) => row.binding) ? true : "Nothing here is bound to an expression.";
    },
    run: () => {
      const single = useEditor.getState().panel?.single;
      if (!single) return;
      const keys = new Set(single.rows.flatMap((row) => (row.binding ? [row.binding.key] : [])));
      for (const key of keys) panelEdit([single.id], { type: "unbind", member: key });
    },
  });
  // Feature 017: group and slide variables. The Variables section does the work; these open it.
  const variableTarget = (state: ReturnType<typeof useEditor.getState>) => {
    const single = state.panel?.single;
    if (single) return single.kind === "group" || single.kind === "row" || single.kind === "column" ? single : null;
    return state.panel?.slide ? "slide" : null;
  };
  const variablesOf = (state: ReturnType<typeof useEditor.getState>) => {
    const target = variableTarget(state);
    if (target === "slide") return state.panel?.slide?.variables ?? [];
    return target ? target.variables : [];
  };
  const request = (action: "add" | "rename" | "remove", name: string | null) => {
    const state = useEditor.getState();
    const n = (state.variablesRequest?.n ?? 0) + 1;
    if (state.panel?.single) useEditor.setState({ panelTab: "variables" });
    if (state.panel?.slide) useEditor.setState({ slidePanelTab: "variables" });
    useEditor.setState({ variablesRequest: { action, name, n } });
  };
  register({
    id: "variable.add",
    consoleName: "vars.name = value",
    label: "Add variable",
    icon: PlusIcon,
    enabled: (state) => (variableTarget(state) ? true : "Select a group, row or column, or the slide."),
    run: () => request("add", null),
  });
  register({
    id: "variable.rename",
    consoleName: "vars.name.rename()",
    label: "Rename variable",
    icon: PencilSimpleIcon,
    enabled: (state) => {
      const n = variablesOf(state).length;
      return n === 1 ? true : n === 0 ? "There is no variable here." : "Double-click a variable's name to rename it.";
    },
    run: () => request("rename", variablesOf(useEditor.getState())[0]?.name ?? null),
  });
  register({
    id: "variable.remove",
    consoleName: "del vars.name",
    label: "Remove variable",
    icon: TrashIcon,
    enabled: (state) => {
      const n = variablesOf(state).length;
      return n === 1 ? true : n === 0 ? "There is no variable here." : "Use the × next to a variable to remove it.";
    },
    run: () => {
      const state = useEditor.getState();
      const target = variableTarget(state);
      const name = variablesOf(state)[0]?.name;
      if (!target || !name) return;
      panelEdit([target === "slide" ? "slide" : target.id], { type: "variable", action: "remove", name, ty: null, text: null });
    },
  });
  registerLayoutActions(useEditor.getState);
  registerKeyActions();
  registerCopyActions(useEditor.getState);
  registerStyleActions();
}
