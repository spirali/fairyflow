//! Copy, cut, paste, duplicate, reorder and tree drops (feature 016).
//!
//! Every edit here is built as console text and run through `run_gui_command`, so undo, echo and
//! the console equivalent come from one path. Copy is the one exception: it changes no document,
//! so the server takes the snapshot itself.

use crate::console::GuiAfter;
use crate::echo;
use crate::protocol::{CopyDrawingsChoice, ReorderStep, ServerMessage};
use crate::session::Session;
use fairyflow_core::{Element, ElementId, ElementKind, Scene};
use std::collections::HashSet;

/// An action waiting for the answer to "own files or share?". The text is the command with the
/// default choice, and with `drawings="share"`.
#[derive(Debug, Clone)]
pub(crate) struct PendingCopy {
    pub copy: String,
    pub share: String,
}

fn is_drawing(element: &Element) -> bool {
    matches!(
        element.kind(),
        ElementKind::Image(image) if image.path().to_ascii_lowercase().ends_with(".kra")
    )
}

/// How many drawings lie in the subtrees of `ids`, each counted once.
pub(crate) fn drawing_count(scene: &Scene, ids: &[ElementId]) -> u32 {
    let mut seen = HashSet::new();
    let mut count = 0;
    for id in ids {
        if let Some(element) = scene.element(id) {
            element.walk(&mut |e| {
                if seen.insert(*e.id()) && is_drawing(e) {
                    count += 1;
                }
            });
        }
    }
    count
}

impl Session {
    /// Ctrl+C: snapshots the selection. Changes nothing, so there is no echo and no undo step.
    pub(crate) fn copy_selection(&mut self) {
        if self.selection.is_empty() {
            return;
        }
        let resolved = self.resolved_document();
        if let Ok(clip) =
            fairyflow_core::copy::snapshot(self.current(), &self.selection, &*resolved)
        {
            self.clipboard = Some(clip);
        }
    }

    /// Ctrl+X: `cut()` on the selection.
    pub(crate) fn cut_selection(&mut self) {
        if self.selection.is_empty() {
            return;
        }
        let text = format!("{}.cut()", echo::target(&self.selection));
        self.run_copy_command(text);
    }

    /// Ctrl+V: `paste()`, after asking about drawing files if the clipboard holds drawings.
    pub(crate) fn paste(&mut self) {
        let Some(clip) = &self.clipboard else {
            return;
        };
        if clip.has_drawings {
            let count = clip
                .roots
                .iter()
                .map(|root| {
                    let mut n = 0;
                    root.element.walk(&mut |e| n += u32::from(is_drawing(e)));
                    n
                })
                .sum();
            let pending = PendingCopy {
                copy: echo::paste(None),
                share: echo::paste(Some("share")),
            };
            return self.ask_about_drawings(count, pending);
        }
        self.run_copy_command(echo::paste(None));
    }

    /// Ctrl+D on elements: `duplicate()`.
    pub(crate) fn duplicate_selection(&mut self) {
        if self.selection.is_empty() {
            return;
        }
        let ids = self.selection.clone();
        let count = drawing_count(self.current(), &ids);
        if count > 0 {
            let pending = PendingCopy {
                copy: echo::duplicate(&ids, None),
                share: echo::duplicate(&ids, Some("share")),
            };
            return self.ask_about_drawings(count, pending);
        }
        self.run_copy_command(echo::duplicate(&ids, None));
    }

    /// Asks whether copied drawings get their own files. The answer runs `pending`.
    pub(crate) fn ask_about_drawings(&mut self, count: u32, pending: PendingCopy) {
        let request = self.server_request();
        self.pending_copy = Some((request, pending));
        self.send(ServerMessage::CopyDrawingsQuestion { request, count });
    }

    pub(crate) fn copy_drawings_answer(&mut self, request: u32, choice: CopyDrawingsChoice) {
        let Some((pending_request, pending)) = self.pending_copy.take() else {
            return;
        };
        if pending_request != request {
            self.pending_copy = Some((pending_request, pending));
            return;
        }
        match choice {
            CopyDrawingsChoice::Cancel => {}
            CopyDrawingsChoice::Copy => self.run_copy_command(pending.copy),
            CopyDrawingsChoice::Share => self.run_copy_command(pending.share),
        }
    }

    /// Runs a copy command; what it printed (the report) is shown as a notice.
    pub(crate) fn run_copy_command(&mut self, text: String) {
        let request = self.server_request();
        self.run_gui_command(
            text,
            request,
            GuiAfter {
                notice_output: true,
                ..GuiAfter::default()
            },
        );
    }

    /// Moves the selection one step, or to an end, within each element's parent.
    pub(crate) fn reorder_selection(&mut self, step: ReorderStep) {
        if self.selection.is_empty() {
            return;
        }
        let member = match step {
            ReorderStep::Forward => "send_forward",
            ReorderStep::Backward => "send_backward",
            ReorderStep::Front => "send_to_front",
            ReorderStep::Back => "send_to_back",
        };
        let text = echo::reorder(&self.selection, member);
        let request = self.server_request();
        self.run_gui_command(
            text,
            request,
            GuiAfter {
                quiet_if_unchanged: true,
                ..GuiAfter::default()
            },
        );
    }

    /// A drop in the element tree.
    pub(crate) fn move_elements(&mut self, ids: Vec<String>, parent: Option<String>, index: usize) {
        let ids: Vec<ElementId> = ids
            .iter()
            .filter_map(|t| ElementId::parse(t).ok())
            .collect();
        let parent = parent.and_then(|t| ElementId::parse(&t).ok());
        let commands = match drop_commands(self.current(), &ids, parent.as_ref(), index) {
            Ok(commands) => commands,
            Err(reason) => return self.refuse("move_elements", reason),
        };
        if commands.is_empty() {
            return;
        }
        let moved: Vec<String> = ids.iter().map(ToString::to_string).collect();
        self.select(&moved);
        let request = self.server_request();
        self.run_gui_command(
            commands.join("\n"),
            request,
            GuiAfter {
                quiet_if_unchanged: true,
                ..GuiAfter::default()
            },
        );
    }
}

/// The console lines that carry out a drop of `ids` into `parent` (the top level for `None`) at
/// `index`, which counts the children of `parent` as the tree shows them, with the dragged rows
/// still where they are. Empty when nothing would change.
pub(crate) fn drop_commands(
    scene: &Scene,
    ids: &[ElementId],
    parent: Option<&ElementId>,
    index: usize,
) -> Result<Vec<String>, String> {
    // The moved elements, in tree order, without those inside another moved element.
    let mut ordered: Vec<ElementId> = Vec::new();
    scene.walk(&mut |e| {
        if ids.contains(e.id())
            && !ids
                .iter()
                .any(|other| other != e.id() && scene.is_within(e.id(), other))
        {
            ordered.push(*e.id());
        }
    });
    if ordered.is_empty() {
        return Ok(Vec::new());
    }
    if let Some(parent) = parent {
        let Some(target) = scene.element(parent) else {
            return Err(format!("no element with ID {parent}"));
        };
        if !target.kind().can_have_children() {
            return Err(format!("{parent} cannot contain other elements"));
        }
        if ordered.iter().any(|id| scene.is_within(parent, id)) {
            return Err("an element cannot be moved inside itself".to_string());
        }
    }
    let siblings: Vec<ElementId> = match parent {
        None => scene.elements().iter().map(|e| *e.id()).collect(),
        Some(parent) => scene
            .element(parent)
            .map(|e| e.children().iter().map(|c| *c.id()).collect())
            .unwrap_or_default(),
    };
    // The index among the siblings that stay, which is where the moved ones go.
    let index = index.min(siblings.len());
    let before_drop = siblings
        .iter()
        .take(index)
        .filter(|id| ordered.contains(id))
        .count();
    let at = index - before_drop;
    let staying: Vec<ElementId> = siblings
        .iter()
        .filter(|id| !ordered.contains(id))
        .cloned()
        .collect();
    let mut wanted = staying;
    for (k, id) in ordered.iter().enumerate() {
        wanted.insert(at + k, *id);
    }
    let mut current = siblings.clone();
    let mut lines = Vec::new();
    for id in &ordered {
        let was_here = current.contains(id);
        let before = current.clone();
        current.retain(|c| c != id);
        let place = wanted.iter().position(|w| w == id).expect("it is wanted");
        let slot = match place.checked_sub(1).map(|p| &wanted[p]) {
            None => 0,
            Some(previous) => current
                .iter()
                .position(|c| c == previous)
                .map_or(0, |p| p + 1),
        };
        current.insert(slot, *id);
        if was_here && current == before {
            continue;
        }
        lines.push(match parent {
            Some(parent) => format!("{parent}.add({id}, {slot})"),
            None => format!("scene.add({id}, {slot})"),
        });
    }
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;
    use fairyflow_core::{Coord, Element, ElementKind, Group, Placement, Rect, Scene, SceneId};

    fn rect(n: u64) -> Element {
        Element::new(
            ElementId::new("rect", n),
            Placement::at(Coord::ZERO, Coord::ZERO),
            ElementKind::Rect(Rect::new(
                (
                    Coord::from_f64(10.0).unwrap(),
                    Coord::from_f64(10.0).unwrap(),
                ),
                fairyflow_core::Color::from_rgba8(0, 0, 0, 255),
                None,
                Coord::ZERO,
            )),
        )
    }

    fn group(n: u64, children: Vec<Element>) -> Element {
        Element::new(
            ElementId::new("group", n),
            Placement::at(Coord::ZERO, Coord::ZERO),
            ElementKind::Group(Group::default()),
        )
        .with_children(children)
    }

    fn scene() -> Scene {
        Scene::new(
            SceneId::parse("a").unwrap(),
            "a".to_string(),
            vec![
                rect(1),
                rect(2),
                rect(3),
                rect(4),
                group(1, vec![rect(5), rect(6)]),
            ],
        )
    }

    fn id(text: &str) -> ElementId {
        ElementId::parse(text).unwrap()
    }

    /// Applies drop lines to a list the way the console does, to check the outcome.
    fn apply(mut list: Vec<&str>, lines: &[String]) -> Vec<String> {
        for line in lines {
            let inner = line.split_once(".add(").unwrap().1.trim_end_matches(')');
            let (moved, slot) = inner.split_once(", ").unwrap();
            list.retain(|x| *x != moved);
            let slot: usize = slot.parse().unwrap();
            list.insert(slot, Box::leak(moved.to_string().into_boxed_str()));
        }
        list.into_iter().map(str::to_string).collect()
    }

    #[test]
    fn a_move_down_counts_the_moved_rows_above_the_drop_out() {
        // Dropping rect1 between rect3 and rect4 is index 3 in the tree as shown.
        let lines = drop_commands(&scene(), &[id("rect1")], None, 3).unwrap();
        assert_eq!(lines, ["scene.add(rect1, 2)"]);
    }

    #[test]
    fn several_elements_keep_their_order_and_land_together() {
        let lines = drop_commands(&scene(), &[id("rect1"), id("rect3")], None, 4).unwrap();
        let result = apply(vec!["rect1", "rect2", "rect3", "rect4", "group1"], &lines);
        assert_eq!(
            result,
            ["rect2", "rect4", "rect1", "rect3", "group1"].map(String::from)
        );
    }

    #[test]
    fn a_drop_into_a_group_goes_to_the_group() {
        let lines = drop_commands(&scene(), &[id("rect2")], Some(&id("group1")), 2).unwrap();
        assert_eq!(lines, ["group1.add(rect2, 2)"]);
    }

    #[test]
    fn nothing_that_would_not_change_gives_a_command() {
        assert!(
            drop_commands(&scene(), &[id("rect2")], None, 1)
                .unwrap()
                .is_empty()
        );
        assert!(
            drop_commands(&scene(), &[id("rect2")], None, 2)
                .unwrap()
                .is_empty()
        );
        assert!(drop_commands(&scene(), &[], None, 0).unwrap().is_empty());
    }

    #[test]
    fn a_group_cannot_go_into_itself_or_its_own_child() {
        assert!(drop_commands(&scene(), &[id("group1")], Some(&id("group1")), 0).is_err());
        assert!(drop_commands(&scene(), &[id("group1")], Some(&id("rect5")), 0).is_err());
    }

    #[test]
    fn a_child_inside_a_moved_group_moves_with_it() {
        let lines = drop_commands(&scene(), &[id("group1"), id("rect5")], None, 0).unwrap();
        assert_eq!(lines, ["scene.add(group1, 0)"]);
    }

    #[test]
    fn a_row_out_of_a_group_goes_to_the_top_level() {
        let lines = drop_commands(&scene(), &[id("rect6")], None, 5).unwrap();
        assert_eq!(lines, ["scene.add(rect6, 5)"]);
    }
}
