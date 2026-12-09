//! Keyframe edits made in the timeline: easing, deleting, adding a key that holds
//! its moment's value, and clearing a track in the current segment. Each is one
//! undo step and is echoed as its console command.

use crate::echo;
use crate::protocol::{KeyPickRow, ServerMessage};
use crate::session::Session;
use fairyflow_core::key_edit::{KeyEdit, KeyPick, apply};
use fairyflow_core::{Ease, ElementId, Property, SegmentId};

/// The variable a timeline row names: `vars.hours` is `hours`.
pub(crate) fn variable_row(property: &str) -> Option<&str> {
    // A component's parameter keeps its prefix: `params.gap` (feature 023).
    property
        .strip_prefix("vars.")
        .or_else(|| property.starts_with("params.").then_some(property))
}

pub(crate) fn pick_row(pick: &KeyPick) -> KeyPickRow {
    KeyPickRow {
        element: pick.element,
        property: match &pick.variable {
            Some(name) if name.starts_with("params.") => name.clone(),
            Some(name) => format!("vars.{name}"),
            None => pick.property.name().to_string(),
        },
        segment: pick.segment.to_string(),
        at: pick.at,
    }
}

pub(crate) fn parse_picks(rows: &[KeyPickRow]) -> Option<Vec<KeyPick>> {
    rows.iter()
        .map(|row| {
            let variable = variable_row(&row.property).map(str::to_string);
            Some(KeyPick {
                element: row.element,
                property: match &variable {
                    Some(_) => Property::X,
                    None => Property::from_name(&row.property)?,
                },
                variable,
                segment: SegmentId::parse(&row.segment).ok()?,
                at: row.at,
            })
        })
        .collect()
}

impl Session {
    /// Runs one keyframe edit as one undo step, echoes it and reports where the keys went.
    /// Returns the picks after the edit, if it was made.
    pub(crate) fn run_key_edit(
        &mut self,
        request: &str,
        picks: &[KeyPick],
        edit: &KeyEdit,
        text: Option<String>,
    ) -> Option<Vec<KeyPick>> {
        self.commit_editor();
        let scene = self.current().clone();
        let result = match apply(&scene, &self.document.settings().constants, picks, edit) {
            Ok(result) => result,
            Err(error) => {
                self.refuse(request, error);
                return None;
            }
        };
        let text = text.unwrap_or_else(|| echo::key_edit(&scene, edit, picks));
        if !result.ops.is_empty() {
            if let Err(error) = self.commit(result.ops) {
                self.refuse(request, error);
                return None;
            }
            self.echo(text);
        }
        self.send(ServerMessage::KeySelection {
            picks: result.picks.iter().map(pick_row).collect(),
        });
        Some(result.picks)
    }

    pub(crate) fn key_ease(&mut self, picks: &[KeyPickRow], ease: &str) {
        let (Some(picks), Some(ease)) = (parse_picks(picks), Ease::parse(ease)) else {
            return self.refuse("key_ease", "unknown keyframe or easing");
        };
        self.run_key_edit("key_ease", &picks, &KeyEdit::Ease { ease }, None);
    }

    pub(crate) fn key_delete(&mut self, picks: &[KeyPickRow]) {
        let Some(picks) = parse_picks(picks) else {
            return self.refuse("key_delete", "unknown keyframe");
        };
        self.run_key_edit("key_delete", &picks, &KeyEdit::Delete, None);
    }

    /// `key_add_here` and `key_hold_here` on a variable row.
    fn variable_key_here(
        &mut self,
        request: &str,
        element: ElementId,
        name: &str,
        segment: &str,
        ms: f64,
        hold: bool,
    ) {
        let Ok(segment) = SegmentId::parse(segment) else {
            return self.refuse(request, "unknown element or segment");
        };
        let edit = KeyEdit::AddHereVariable {
            element,
            name: name.to_string(),
            segment,
            at: fairyflow_core::timeline::round_to_frame(ms),
            ease: self.document.settings().transition_ease,
            hold,
        };
        self.run_key_edit(request, &[], &edit, None);
    }

    pub(crate) fn key_add_here(
        &mut self,
        element: ElementId,
        property: &str,
        segment: &str,
        ms: f64,
    ) {
        if let Some(name) = variable_row(property) {
            return self.variable_key_here("key_add_here", element, name, segment, ms, false);
        }
        let (Some(property), Ok(segment)) =
            (Property::from_name(property), SegmentId::parse(segment))
        else {
            return self.refuse("key_add_here", "unknown element, property or segment");
        };
        let at = fairyflow_core::timeline::round_to_frame(ms);
        let edit = KeyEdit::AddHere {
            element,
            property,
            segment,
            at,
            ease: self.document.settings().transition_ease,
        };
        if let Some(picks) = self.run_key_edit("key_add_here", &[], &edit, None)
            && let Some(pick) = picks.first()
        {
            let index = self.current().segment_index(&segment);
            if let Some(index) = index {
                let scene = self.current().clone();
                self.timeline.seek(&scene, index, f64::from(pick.at));
                self.publish_state();
                self.request_frame();
            }
        }
    }

    pub(crate) fn key_hold_here(
        &mut self,
        element: ElementId,
        property: &str,
        segment: &str,
        ms: f64,
    ) {
        if let Some(name) = variable_row(property) {
            return self.variable_key_here("key_hold_here", element, name, segment, ms, true);
        }
        let (Some(property), Ok(segment)) =
            (Property::from_name(property), SegmentId::parse(segment))
        else {
            return self.refuse("key_hold_here", "unknown element, property or segment");
        };
        let edit = KeyEdit::HoldHere {
            element,
            property,
            segment,
            at: fairyflow_core::timeline::round_to_frame(ms),
            ease: self.document.settings().transition_ease,
        };
        self.run_key_edit("key_hold_here", &[], &edit, None);
    }

    /// Wait (insert) or Remove time at the playhead, as one undo step (FR-028, FR-029).
    pub(crate) fn change_time(&mut self, insert: bool, ms: f64) {
        let request = if insert { "insert_time" } else { "remove_time" };
        if !ms.is_finite() || ms <= 0.0 {
            return self.refuse(request, "the amount must be more than 0 seconds");
        }
        self.commit_editor();
        let scene = self.current().clone();
        let index = self.timeline.index();
        let at = self.timeline.ms();
        let result = if insert {
            fairyflow_core::timeline::insert_time(
                &scene,
                &self.document.settings().constants,
                index,
                at,
                ms,
            )
        } else {
            fairyflow_core::timeline::remove_time(&scene, index, at, ms)
        };
        let ops = match result {
            Ok(ops) => ops,
            Err(error) => return self.refuse(request, error),
        };
        if ops.is_empty() {
            return;
        }
        let at = fairyflow_core::timeline::round_to_frame(at);
        match self.commit(ops) {
            Ok(()) => {
                // Wait leaves the playhead where the inserted time ends.
                if insert {
                    self.move_playhead_within_segment(
                        at + fairyflow_core::timeline::round_to_frame(ms),
                    );
                }
                self.echo(echo::change_time(insert, ms, at));
            }
            Err(error) => self.refuse(request, error),
        }
    }

    /// Retimes a segment of the current scene to last `ms`, as one undo step: every key in it
    /// scales in proportion (the Duration field, feature 034).
    pub(crate) fn set_segment_duration(&mut self, index: usize, ms: f64) {
        use fairyflow_core::timeline::round_to_frame;
        const REQUEST: &str = "set_segment_duration";
        self.commit_editor();
        let scene = self.current().clone();
        let Some(&old) = scene.durations().get(index) else {
            return self.refuse(REQUEST, "that segment does not exist");
        };
        let playhead = self.timeline.ms();
        let ops = match fairyflow_core::timeline::set_duration(&scene, index, ms) {
            Ok(ops) => ops,
            Err(error) => return self.refuse(REQUEST, error),
        };
        if ops.is_empty() {
            return;
        }
        let new = round_to_frame(ms);
        match self.commit(ops) {
            Ok(()) => {
                if index == self.timeline.index() {
                    let moved = if playhead >= f64::from(old) {
                        new
                    } else {
                        round_to_frame(playhead * f64::from(new) / f64::from(old))
                    };
                    self.move_playhead_within_segment(moved);
                }
                self.echo(echo::segment_duration(index, new));
            }
            Err(error) => self.refuse(REQUEST, error),
        }
    }

    /// Shortens a segment of the current scene to its latest key, as one undo step: Remove
    /// time over its idle tail.
    pub(crate) fn remove_idle_time(&mut self, index: usize) {
        self.commit_editor();
        let scene = self.current().clone();
        let Some(&Some((from, to))) = scene.idle_tails().get(index) else {
            return self.refuse("remove_idle_time", "the segment has no idle time");
        };
        use fairyflow_core::timeline::{FRAMES_PER_SECOND, round_to_frame};
        // Remove time rounds to whole frames. A latest key between frames would be rounded
        // into the removed time and deleted (keys are made on frames; only an edited file has one).
        if round_to_frame(f64::from(from)) != from {
            return self.refuse(
                "remove_idle_time",
                "the segment's latest key is between frames",
            );
        }
        // At least the whole tail, in frames: it stops at the segment's end.
        let frames = (f64::from(to - from) * FRAMES_PER_SECOND / 1000.0).ceil();
        let amount = f64::from(round_to_frame(frames * 1000.0 / FRAMES_PER_SECOND));
        let ops =
            match fairyflow_core::timeline::remove_time(&scene, index, f64::from(from), amount) {
                Ok(ops) => ops,
                Err(error) => return self.refuse("remove_idle_time", error),
            };
        match self.commit(ops) {
            Ok(()) => self.echo(echo::remove_idle_time(index, amount, from)),
            Err(error) => self.refuse("remove_idle_time", error),
        }
    }

    pub(crate) fn track_clear(&mut self, id: ElementId, property: &str) {
        let Some(property) = Property::from_name(property) else {
            return self.refuse("track_clear", "unknown element or property");
        };
        let scene = self.current();
        let segment = *scene.segments()[self.timeline.index()].id();
        let keys = if id == ElementId::slide_owner() {
            scene.camera().tracks.get(&property).map(Vec::as_slice)
        } else {
            scene.element(&id).and_then(|e| e.track(property))
        };
        let picks: Vec<KeyPick> = keys
            .unwrap_or_default()
            .iter()
            .filter(|k| k.seg == segment)
            .map(|k| KeyPick {
                element: id,
                property,
                variable: None,
                segment,
                at: k.at,
            })
            .collect();
        if picks.is_empty() {
            return;
        }
        let text = format!("{id}.clear_keys(\"{}\")", property.name());
        self.run_key_edit("track_clear", &picks, &KeyEdit::Delete, Some(text));
    }
}
