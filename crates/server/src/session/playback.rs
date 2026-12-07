//! Playback of the console document.

use super::*;

impl Session {
    pub fn present_connected(&mut self) {
        self.present.connected();
    }

    pub fn present_disconnected(&mut self) {
        self.present.disconnected();
        self.try_start_code_reload();
    }

    pub fn handle_present(&mut self, message: crate::present_protocol::PresentClientMessage) {
        self.present.handle(&self.document, message, Instant::now());
        self.try_start_code_reload();
    }

    pub fn present_deadline(&self) -> Option<Instant> {
        self.present.deadline()
    }

    pub fn present_tick(&mut self, now: Instant) {
        self.present.tick(&self.document, now);
        self.try_start_code_reload();
    }

    pub fn take_present_outbound(&mut self) -> Vec<crate::present_protocol::PresentServerMessage> {
        let project_name = self.project_name().to_string();
        self.present.take_outbound(&self.document, &project_name)
    }

    pub fn next_present_render(&mut self) -> Option<RenderJob> {
        let context = self.context.clone();
        let baking = &self.baking;
        self.present
            .next_render(&self.document, &context, &|id| baking.playing(id))
    }

    /// The present window's state, for tests.
    pub fn present(&self) -> &crate::present::PresentSession {
        &self.present
    }

    /// The present window's state, for tests that drive its clock.
    pub fn present_mut(&mut self) -> (&mut crate::present::PresentSession, &Document) {
        (&mut self.present, &self.document)
    }

    pub fn timeline_deadline(&self) -> Option<Instant> {
        match (self.next_tick, self.thumbnail_deadline()) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    pub fn timeline_tick(&mut self, now: Instant) {
        if !self.timeline.is_playing() {
            self.next_tick = None;
            return;
        }
        let scene = self
            .document
            .scene(&self.current_scene)
            .expect("the current scene exists");
        let now_ms = self.clock.ms(now);
        match self.timeline.tick(scene, now_ms) {
            Tick::Idle => self.next_tick = None,
            Tick::Moved => {
                // On a fixed grid, so that timer delays do not add up.
                let planned = self.next_tick.unwrap_or(now) + TICK;
                self.next_tick = Some(planned.max(now));
                self.request_frame();
            }
            Tick::Finished => {
                self.playback_ended();
                self.try_start_code_reload();
            }
        }
    }

    /// Clears the small differences partial frames can leave on rotated edges.
    pub(super) fn playback_ended(&mut self) {
        self.next_tick = None;
        self.force_full_frame();
        self.publish_state();
        self.apply_pending_images();
    }

    pub(crate) fn stop_playback(&mut self) {
        if self.timeline.is_playing() {
            self.timeline.stop();
            self.playback_ended();
        }
    }

    pub(super) fn playback_command(&mut self, command: fn(&mut Timeline, &Scene, f64)) {
        self.cancel_gesture();
        self.commit_editor();
        // A scene whose bindings call Python functions is baked first, so playback runs none.
        if !self.timeline.is_playing() {
            let scene = self.current_scene.clone();
            if !self.bake_before(crate::baking::Intent::Playback(command), &[scene]) {
                return;
            }
        }
        self.playback_now(command);
    }

    pub(crate) fn start_present(&mut self, from: crate::present_protocol::PresentStart) {
        let segment = self.timeline.index();
        self.present
            .start(&self.document, from, &self.current_scene, segment);
    }

    /// Asks for the talk as it is now to be played in the native player, from the playhead's
    /// segment. A second request while one is being prepared is dropped.
    pub(crate) fn present_native(&mut self) {
        if self.player_preparing {
            return;
        }
        let Some(scene) = self
            .document
            .scenes()
            .iter()
            .position(|s| *s.id() == self.current_scene)
        else {
            return;
        };
        self.player_preparing = true;
        self.player_job = Some(crate::native_player::PlayerJob {
            document: self.document.clone(),
            root: self.files.root().to_path_buf(),
            calls: self.calls.clone(),
            scene,
            segment: self.timeline.index(),
        });
        self.notice(NoticeLevel::Info, "Opening the native player\u{2026}", None);
    }

    /// The talk to export and play, if one was asked for.
    pub fn take_player_job(&mut self) -> Option<crate::native_player::PlayerJob> {
        self.player_job.take()
    }

    pub fn player_report(&mut self, report: crate::native_player::PlayerReport) {
        self.player_preparing = false;
        if let crate::native_player::PlayerReport::Failed(reason) = report {
            let text = format!("Cannot play in the native player: {reason}");
            self.notice(NoticeLevel::Warning, &text, None);
        }
    }

    pub(crate) fn playback_now(&mut self, command: fn(&mut Timeline, &Scene, f64)) {
        let scene = self
            .document
            .scene(&self.current_scene)
            .expect("the current scene exists");
        let now = Instant::now();
        let now_ms = self.clock.ms(now);
        let before = self.timeline.index();
        command(&mut self.timeline, scene, now_ms);
        if self.timeline.is_playing() {
            self.next_tick = Some(now + TICK);
        } else {
            self.next_tick = None;
            self.force_full_frame();
        }
        if self.timeline.index() != before {
            self.publish_state();
        }
        self.request_frame();
    }

    pub(crate) fn move_playhead_within_segment(&mut self, ms: u32) {
        let scene = self
            .document
            .scene(&self.current_scene)
            .expect("the current scene exists");
        self.timeline
            .seek(scene, self.timeline.index(), f64::from(ms));
        self.request_frame();
    }

    pub(super) fn moved_playhead(&mut self, previous_segment: usize) {
        if self.timeline.index() != previous_segment {
            self.publish_state();
        }
        self.request_frame();
    }

    pub(super) fn seek(&mut self, segment: &str, ms: f64) {
        let scene = self
            .document
            .scene(&self.current_scene)
            .expect("the current scene exists");
        let Some(index) = SegmentId::parse(segment)
            .ok()
            .and_then(|id| scene.segment_index(&id))
        else {
            return self.refuse("seek", "unknown segment");
        };
        let before = self.timeline.index();
        self.timeline.seek(scene, index, ms);
        self.moved_playhead(before);
    }

    pub(super) fn go_segment(&mut self, index: usize) {
        let scene = self
            .document
            .scene(&self.current_scene)
            .expect("the current scene exists");
        let before = self.timeline.index();
        self.timeline.seek(scene, index, f64::MAX);
        self.moved_playhead(before);
    }

    pub(super) fn step_frames(&mut self, count: i32) {
        let scene = self
            .document
            .scene(&self.current_scene)
            .expect("the current scene exists");
        let before = self.timeline.index();
        self.timeline.step_frames(scene, count);
        self.moved_playhead(before);
    }

    pub(super) fn go_edge(&mut self, end: bool) {
        let scene = self
            .document
            .scene(&self.current_scene)
            .expect("the current scene exists");
        let before = self.timeline.index();
        self.timeline
            .seek(scene, before, if end { f64::MAX } else { 0.0 });
        self.moved_playhead(before);
    }

    pub(super) fn go_key(&mut self, forward: bool) {
        // The keys the timeline shows, so every diamond on it can be reached: the selection's
        // descendants, component params and variables included.
        let times: std::collections::BTreeSet<u32> = self
            .track_rows()
            .iter()
            .flat_map(|row| row.keys.iter().map(|k| k.at))
            .collect();
        let scene = self.current().clone();
        let index = self.timeline.index();
        let ms = self.timeline.ms();
        let target = if forward {
            times.iter().copied().find(|t| f64::from(*t) > ms)
        } else {
            times.iter().rev().copied().find(|t| f64::from(*t) < ms)
        };
        if let Some(target) = target {
            self.timeline.seek(&scene, index, f64::from(target));
            self.request_frame();
        }
    }

    pub(super) fn set_record(&mut self, on: bool) {
        self.timeline.record = on;
        self.publish_state();
    }

    pub(super) fn add_cue(&mut self) {
        self.commit_editor();
        let scene = self.current().clone();
        let colors = self.document.settings().constants.clone();
        match add_cue(
            &scene,
            &colors,
            self.timeline.index(),
            self.timeline.ms(),
            None,
        ) {
            Ok(edit) => match self.commit(edit.ops) {
                Ok(()) => {
                    self.echo("cue()".to_string());
                    if let Some(new) = edit.moved_to {
                        let scene = self
                            .document
                            .scene(&self.current_scene)
                            .expect("the current scene exists");
                        let index = scene.segment_index(&new).unwrap_or(0);
                        self.timeline.seek(scene, index, 0.0);
                        self.publish_state();
                        self.request_frame();
                    }
                }
                Err(error) => self.refuse("add_cue", error),
            },
            Err(error) => self.refuse("add_cue", error),
        }
    }

    pub(super) fn segment_position(&self, segment: &str) -> Option<usize> {
        SegmentId::parse(segment)
            .ok()
            .and_then(|id| self.current().segment_index(&id))
    }

    pub(super) fn rename_cue(&mut self, segment: &str, name: Option<String>) {
        let Some(index) = self.segment_position(segment) else {
            return self.refuse("rename_cue", "unknown segment");
        };
        let name = name.filter(|n| !n.is_empty());
        let op = Op::RenameCue {
            scene: self.current_scene.clone(),
            id: *self.current().segments()[index].id(),
            name: name.clone(),
        };
        match self.commit(vec![op]) {
            Ok(()) => self.echo(echo::rename_cue(index, name.as_deref())),
            Err(error) => self.refuse("rename_cue", error),
        }
    }

    pub(super) fn delete_cue(&mut self, segment: &str) {
        let Some(index) = self.segment_position(segment) else {
            return self.refuse("delete_cue", "unknown segment");
        };
        let scene = self.current().clone();
        let result = delete_cue(&scene, index).and_then(|ops| self.commit(ops));
        match result {
            Ok(()) => self.echo(echo::delete_cue(index)),
            Err(error) => self.refuse("delete_cue", error),
        }
    }

    pub(super) fn set_lifetime(&mut self, id: ElementId, from: Option<u32>, to: Option<u32>) {
        let scene = self.current();
        let Some(element) = scene.element(&id) else {
            return self.refuse("set_lifetime", "unknown element");
        };
        let segment = |index: Option<u32>| {
            index.and_then(|i| scene.segments().get(i as usize).map(|s| *s.id()))
        };
        let lifetime = Lifetime {
            from: segment(from),
            to: segment(to),
        };
        let text = echo::lifetime(&id, element.lifetime(), &lifetime, from, to);
        let op = Op::SetLifetime {
            scene: self.current_scene.clone(),
            id,
            lifetime,
        };
        match self.commit(vec![op]) {
            Ok(()) => self.echo(text),
            Err(error) => self.refuse("set_lifetime", error),
        }
    }

    pub(super) fn born_here(&mut self, fade: bool) {
        if self.selection.is_empty() {
            return;
        }
        self.commit_editor();
        let fade_ms = fade.then_some(DEFAULT_FADE_MS);
        let scene = self.current().clone();
        let text = echo::born_here(&self.selection, fade);
        let result = born_here(
            &scene,
            &self.selection,
            self.timeline.index(),
            fade_ms,
            None,
            self.document.settings(),
        )
        .and_then(|ops| self.commit(ops));
        match result {
            Ok(()) => self.echo(text),
            Err(error) => self.refuse("born_here", error),
        }
    }
}
