import { ArrowCounterClockwiseIcon, FloppyDiskIcon, PaletteIcon } from "@phosphor-icons/react";
import { register } from "../app/actions";
import type { PropertyRow } from "../connection/generated/PropertyRow";
import { type EditorState, useEditor } from "../connection/store";
import { panelEdit } from "./usePanelEdit";

const NO_STYLE = "Select shapes, paths, text or code.";
const NOTHING_SET = "Nothing is set on the selection: it takes everything from its style.";

/** The selection's elements, when they all have a style and can change. */
function styled(state: EditorState): { targets: string[]; name: string | null; overrides: boolean } | string {
  const panel = state.panel;
  if (!panel?.style) return NO_STYLE;
  if (panel.read_only) return "The selection cannot change now.";
  const targets = panel.single ? [panel.single.id] : (panel.multi?.ids ?? []);
  return { targets, ...panel.style };
}

/** The appearance members that are set on the selection itself, as `inherit()` names them. */
export function setMembers(rows: readonly PropertyRow[]): string[] {
  return rows.flatMap((row) =>
    (row.parts.length > 0 ? row.parts : [row])
      .filter((value) => value.styled && value.source === "static")
      .map((value) => value.member),
  );
}

const rowsOf = (state: EditorState) => state.panel?.single?.rows ?? state.panel?.multi?.rows ?? [];

/** The style actions of the command palette, under their console names (feature 028). */
export function registerStyleActions(): void {
  register({
    id: "style.new",
    consoleName: "project.styles.from_element()",
    label: "New style from selection",
    icon: PaletteIcon,
    enabled: (state) => {
      const found = styled(state);
      if (typeof found === "string") return found;
      return found.targets.length === 1 ? true : "Select one element.";
    },
    run: () => useEditor.setState({ panelTab: "style", newStylePrompt: true }),
  });
  register({
    id: "style.update",
    consoleName: "update_from()",
    label: "Update style from selection",
    icon: FloppyDiskIcon,
    enabled: (state) => {
      const found = styled(state);
      if (typeof found === "string") return found;
      if (found.targets.length !== 1) return "Select one element.";
      return found.overrides ? true : NOTHING_SET;
    },
    run: () => {
      const found = styled(useEditor.getState());
      if (typeof found !== "string") panelEdit(found.targets, { type: "update_style" });
    },
  });
  register({
    id: "style.reset_all",
    consoleName: "inherit()",
    label: "Reset all to style",
    icon: ArrowCounterClockwiseIcon,
    enabled: (state) => {
      const found = styled(state);
      if (typeof found === "string") return found;
      return found.overrides ? true : NOTHING_SET;
    },
    run: () => {
      const found = styled(useEditor.getState());
      if (typeof found !== "string") panelEdit(found.targets, { type: "inherit", member: null });
    },
  });
  // One property at a time is chosen in its row's menu; from here, the only one there is.
  register({
    id: "style.reset",
    consoleName: "inherit(member)",
    label: "Reset to style",
    icon: ArrowCounterClockwiseIcon,
    enabled: (state) => {
      const found = styled(state);
      if (typeof found === "string") return found;
      const members = setMembers(rowsOf(state));
      if (members.length === 1) return true;
      if (members.length === 0) return NOTHING_SET;
      return "Several properties are set: use Reset to style in a property's menu.";
    },
    run: () => {
      const state = useEditor.getState();
      const found = styled(state);
      const [member, ...rest] = setMembers(rowsOf(state));
      if (typeof found !== "string" && member && rest.length === 0) {
        panelEdit(found.targets, { type: "inherit", member });
      }
    },
  });
}
