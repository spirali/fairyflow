//! Frame of the console document.

use super::*;

impl Session {
    pub(crate) fn request_frame(&mut self) {
        self.needs_frame = true;
    }

    /// Drops a requested frame that would show the same picture, publishing the panel's view
    /// that it would have carried.
    pub(crate) fn skip_frame(&mut self) {
        if self.needs_frame && self.last_frame.is_some() {
            self.needs_frame = false;
            self.publish_properties();
        }
    }

    /// Whether a frame is wanted and will publish the panel's view with it.
    pub(crate) fn frame_requested(&self) -> bool {
        self.needs_frame && self.viewport.is_some()
    }

    // ---- rendering ------------------------------------------------------

    pub(crate) fn displayed_scene(&self) -> &Scene {
        self.displayed().1
    }

    /// The scene as shown, and which preview it comes from (0 for none: the document).
    pub(super) fn displayed(&self) -> (u8, &Scene) {
        let previews = [
            self.key_gesture.as_ref().and_then(|g| g.preview.as_ref()),
            self.panel_gesture.as_ref().and_then(|g| g.preview.as_ref()),
            self.panel_pending.as_ref(),
            self.dry.preview.as_ref(),
            self.gesture.as_ref().and_then(|g| g.preview.as_ref()),
            self.shape_editing
                .pen
                .as_ref()
                .and_then(|p| p.preview.as_ref()),
            self.editor.as_ref().and_then(|e| e.preview.as_ref()),
        ];
        previews
            .into_iter()
            .enumerate()
            .find_map(|(i, preview)| preview.map(|scene| (i as u8 + 1, scene)))
            .unwrap_or_else(|| {
                let scene = self
                    .document
                    .scene(&self.current_scene)
                    .expect("the current scene exists");
                (0, scene)
            })
    }

    /// The scene as shown, evaluated at the playhead. Shared until something it reads changes.
    pub(crate) fn resolved(&self) -> Arc<ResolvedScene> {
        let (source, scene) = self.displayed();
        if source == 0 {
            // No preview: the scene shown is the document's, shared with `resolved_document`.
            return self.resolved_document();
        }
        let at = (self.timeline.index(), self.timeline.ms());
        self.eval_cache.get(
            Slot::Displayed,
            source,
            scene.id(),
            at,
            self.outside_inputs(),
            || {
                fairyflow_core::evaluate_with(
                    scene,
                    self.document.settings(),
                    at.0,
                    at.1,
                    &*self.context,
                    &self.calls_for(scene.id()),
                    &self.document.place_for(scene),
                )
            },
        )
    }

    /// What evaluations read besides the scene that can change between edits: how many images
    /// have been loaded from disk, and the registered functions' generation.
    pub(super) fn outside_inputs(&self) -> (u64, u64) {
        (
            fairyflow_raster::image_cache::image_load_count(&self.context),
            self.calls.generation(),
        )
    }

    /// Image files changed on disk: a missing or broken image may now load (feature 024).
    pub fn image_files_changed(&self) {
        self.eval_cache.invalidate();
    }

    /// The current scene of the document, ignoring any preview, evaluated at the playhead.
    pub(crate) fn resolved_document(&self) -> Arc<ResolvedScene> {
        let scene = self.current();
        let at = (self.timeline.index(), self.timeline.ms());
        self.eval_cache.get(
            Slot::Document,
            0,
            scene.id(),
            at,
            self.outside_inputs(),
            || {
                fairyflow_core::evaluate_with(
                    scene,
                    self.document.settings(),
                    at.0,
                    at.1,
                    &*self.context,
                    &self.calls_for(scene.id()),
                    &self.document.place_for(scene),
                )
            },
        )
    }

    /// Handles and guides for the frame: a selected arrow's, and anchor dots
    /// while Ctrl-dragging an end.
    pub(super) fn overlay(&self, resolved: &ResolvedScene) -> Option<crate::protocol::Overlay> {
        let arrow = match self.selection.as_slice() {
            [id] => crate::path_ends::overlay(self.displayed_scene(), resolved, id),
            _ => None,
        };
        let anchors = self
            .gesture
            .as_ref()
            .map(|g| g.anchors.clone())
            .unwrap_or_default();
        let marquee = self.gesture.as_ref().and_then(|g| g.marquee.clone());
        let (mode, nodes) = self
            .shape_overlay(resolved)
            .unwrap_or((crate::protocol::OverlayMode::Selected, Vec::new()));
        let layout = self.layout_overlay(resolved);
        let text_cursor = self.text_cursor();
        let ghost = self.gesture.as_ref().and_then(|g| g.ghost.clone());
        let grid = self.dry_run_grid();
        let hover = self.node_hover_overlay(resolved);
        let relations = if self.selection.is_empty() {
            Vec::new()
        } else {
            let (source, scene) = self.displayed();
            let revision = self.eval_cache.scene_revision(source, scene.id());
            let references = self.references.get(revision, || {
                std::sync::Arc::new(crate::binding_overlay::scene_references(scene))
            });
            crate::binding_overlay::relations(&references, resolved, &self.selection)
        };
        let moving = self.gesture.as_ref().is_some_and(|g| g.moves());
        let placeholders = crate::layout_overlay::placeholders(self.displayed_scene(), resolved);
        let resize = self.resize_overlay(resolved);
        (arrow.is_some()
            || resize.is_some()
            || !relations.is_empty()
            || hover.is_some()
            || !anchors.is_empty()
            || !nodes.is_empty()
            || marquee.is_some()
            || layout.is_some()
            || text_cursor.is_some()
            || ghost.is_some()
            || grid.is_some()
            || !placeholders.is_empty())
        .then_some(crate::protocol::Overlay {
            mode,
            arrow,
            anchors,
            nodes,
            marquee,
            layout,
            text_cursor,
            ghost,
            grid,
            hover,
            relations,
            moving,
            placeholders,
            resize,
        })
    }

    /// The next frame to render, if one is wanted and none is in flight. Only
    /// the region that changed since the previous frame is rendered.
    pub fn next_render(&mut self) -> Option<RenderJob> {
        if self.in_flight.is_some() || !self.needs_frame {
            return None;
        }
        let target_width = self.viewport.as_ref()?.device_width;
        self.needs_frame = false;
        self.next_seq = self.next_seq.wrapping_add(1);
        let seq = self.next_seq;
        self.in_flight = Some(seq);

        let settings = self.document.shared_settings();
        let resolved = self.resolved();
        self.report_diagnostics(&resolved);
        let (frame_width, frame_height) = frame_size(&settings, target_width);
        let scale = f64::from(target_width) / f64::from(settings.resolution.0);
        let regions = match &self.last_frame {
            Some(last) if last.scene == self.current_scene && last.device_width == target_width => {
                Some(changed_regions(
                    &resolved,
                    &last.resolved,
                    scale,
                    frame_width,
                    frame_height,
                ))
            }
            _ => None,
        };

        let bounds = self
            .selection
            .iter()
            .filter(|id| resolved.get(id).is_some_and(|e| e.alive))
            .filter_map(|id| {
                (self.displayed_scene().element(id))
                    .and_then(|e| crate::layout_overlay::placeholder_box(e, &resolved))
                    .or_else(|| resolved.bounds_of(id))
                    .map(|b| ElementBounds {
                        id: id.to_string(),
                        x: b.x,
                        y: b.y,
                        w: b.w,
                        h: b.h,
                    })
            })
            .collect();
        let visible = self
            .selection
            .iter()
            .filter_map(|id| {
                let element = resolved.get(id).filter(|e| e.alive)?;
                let b = element.visible.filter(|b| b.w > 0.0 && b.h > 0.0)?;
                Some(ElementBounds {
                    id: id.to_string(),
                    x: b.x,
                    y: b.y,
                    w: b.w,
                    h: b.h,
                })
            })
            .collect();
        let overlay = self.overlay(&resolved).map(Box::new);
        self.publish_properties_with(&resolved);
        self.publish_swatches_with(&resolved);
        self.send(ServerMessage::Geometry {
            seq,
            frame_width,
            frame_height,
            bounds,
            visible,
            segment: self.timeline.index() as u32,
            ms: self.timeline.ms(),
            playing: self.timeline.is_playing(),
            preparing: self.preparing(),
            overlay,
        });
        self.last_frame = Some(LastFrame {
            scene: self.current_scene.clone(),
            device_width: target_width,
            resolved: resolved.clone(),
        });
        Some(RenderJob {
            context: self.context.clone(),
            seq,
            resolved,
            settings,
            target_width,
            regions,
        })
    }

    /// Forgets the last frame after a change that can alter every pixel.
    pub(crate) fn force_full_frame(&mut self) {
        self.last_frame = None;
        self.needs_frame = true;
    }

    // ---- editing --------------------------------------------------------
}
