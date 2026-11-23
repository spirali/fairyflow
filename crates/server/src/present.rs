//! "Present from here": the present window's own place in the talk, independent of
//! the editor's playhead (research R-14). Inside a scene it plays exactly as the
//! editor does, through the same `Timeline`; at a scene's edges Next and Back move
//! to the neighbouring scene (FR-023). It always shows the current document (R-17).

use crate::playback::{Tick, Timeline};
use crate::present_protocol::{PresentClientMessage, PresentServerMessage, PresentStart};
use crate::render_worker::RenderJob;
use ff2_core::{Document, ResolvedScene, Scene, SceneId};
use ff2_raster::{RenderContext, frame_size};
use std::sync::Arc;
use std::time::{Duration, Instant};

const TICK: Duration = Duration::from_micros(33_333);

struct LastFrame {
    scene: SceneId,
    width: u32,
    resolved: Arc<ResolvedScene>,
}

/// The present window's state. Session-only: never saved, never an undo step.
#[derive(Default)]
pub struct PresentSession {
    connected: bool,
    /// The presented scene and where it stood in the scene list.
    place: Option<(SceneId, usize, Timeline)>,
    /// The device width the window asked for.
    device_width: Option<u32>,
    in_flight: Option<u32>,
    needs_frame: bool,
    last_frame: Option<LastFrame>,
    sent_size: Option<u32>,
    next_seq: u32,
    next_tick: Option<Instant>,
    sent_state: Option<(SceneId, usize, bool)>,
    outbound: Vec<PresentServerMessage>,
}

impl PresentSession {
    /// The presented scene, segment position and milliseconds into it.
    pub fn moment(&self) -> Option<(&SceneId, usize, f64)> {
        self.place
            .as_ref()
            .map(|(id, _, t)| (id, t.index(), t.ms()))
    }

    pub fn is_playing(&self) -> bool {
        self.place.as_ref().is_some_and(|(_, _, t)| t.is_playing())
    }

    /// Starts (or restarts) presenting from the editor's scene and playhead segment.
    pub fn start(
        &mut self,
        document: &Document,
        from: PresentStart,
        editor_scene: &SceneId,
        editor_segment: usize,
    ) {
        let scenes = document.scenes();
        let (index, segment) = match from {
            PresentStart::Beginning => (0, 0),
            PresentStart::Scene | PresentStart::Segment => {
                let index = scenes
                    .iter()
                    .position(|s| s.id() == editor_scene)
                    .unwrap_or(0);
                (
                    index,
                    if from == PresentStart::Segment {
                        editor_segment
                    } else {
                        0
                    },
                )
            }
        };
        let Some(scene) = scenes.get(index) else {
            return;
        };
        let mut timeline = Timeline::at_start(scene);
        timeline.seek(scene, segment, 0.0);
        self.place = Some((scene.id().clone(), index, timeline));
        self.next_tick = None;
        self.force_full();
    }

    pub fn connected(&mut self) {
        self.connected = true;
        self.in_flight = None;
        self.sent_size = None;
        self.sent_state = None;
        self.outbound.clear();
        self.force_full();
    }

    pub fn disconnected(&mut self) {
        self.connected = false;
        self.in_flight = None;
        self.next_tick = None;
        if let Some((_, _, timeline)) = &mut self.place {
            timeline.stop();
        }
    }

    /// Asks for a whole new frame, as after an image reload.
    pub fn force_full(&mut self) {
        self.last_frame = None;
        self.needs_frame = true;
    }

    /// The document changed: show it at the same moment, keeping to a scene that exists.
    pub fn document_changed(&mut self, document: &Document) {
        let Some((id, index, timeline)) = &mut self.place else {
            return;
        };
        let scenes = document.scenes();
        let scene = match scenes.iter().position(|s| s.id() == id) {
            Some(position) => {
                *index = position;
                &scenes[position]
            }
            None => {
                // The scene now in its place, or the last one.
                let position = (*index).min(scenes.len() - 1);
                *index = position;
                *id = scenes[position].id().clone();
                *timeline = Timeline::at_start(&scenes[position]);
                &scenes[position]
            }
        };
        timeline.settle(scene);
        self.needs_frame = true;
    }

    fn scene<'a>(&self, document: &'a Document) -> Option<&'a Scene> {
        self.place
            .as_ref()
            .and_then(|(id, _, _)| document.scene(id))
    }

    pub fn handle(&mut self, document: &Document, message: PresentClientMessage, now: Instant) {
        match message {
            PresentClientMessage::Viewport { width, dpr, .. } => {
                if width.is_finite() && dpr.is_finite() && width >= 1.0 && dpr > 0.0 {
                    let device = (width * dpr).round().clamp(1.0, 16_384.0) as u32;
                    // At most twice the slide's width (research R-15).
                    let cap = document.settings().resolution.0.saturating_mul(2).max(1);
                    let device = device.min(cap);
                    if self.device_width != Some(device) {
                        self.device_width = Some(device);
                        self.force_full();
                    }
                }
            }
            PresentClientMessage::FrameAck { seq } => {
                if self.in_flight == Some(seq) {
                    self.in_flight = None;
                }
            }
            PresentClientMessage::Next => self.next(document, now),
            PresentClientMessage::Back => self.back(document, now),
            PresentClientMessage::Home => self.edge(document, false),
            PresentClientMessage::End => self.edge(document, true),
        }
    }

    /// Plays forward to the next cue, or opens the next scene at its start.
    pub fn next(&mut self, document: &Document, now: Instant) {
        let Some(scene) = self.scene(document).cloned() else {
            return;
        };
        let Some((_, index, timeline)) = &mut self.place else {
            return;
        };
        let last = scene.segments().len() - 1;
        let at_end = !timeline.is_playing()
            && timeline.index() == last
            && timeline.ms() >= f64::from(scene.durations()[last]);
        if at_end {
            if let Some(next) = document.scenes().get(*index + 1) {
                let index = *index + 1;
                self.place = Some((next.id().clone(), index, Timeline::at_start(next)));
                self.needs_frame = true;
            }
            return;
        }
        timeline.next(&scene, now);
        self.schedule(now);
    }

    /// Plays the previous segment in reverse, or opens the previous scene at its end.
    pub fn back(&mut self, document: &Document, now: Instant) {
        let Some(scene) = self.scene(document).cloned() else {
            return;
        };
        let Some((_, index, timeline)) = &mut self.place else {
            return;
        };
        let at_start = !timeline.is_playing() && timeline.index() == 0 && timeline.ms() <= 0.0;
        if at_start {
            if *index > 0
                && let Some(previous) = document.scenes().get(*index - 1)
            {
                let mut timeline = Timeline::at_start(previous);
                let last = previous.segments().len() - 1;
                timeline.seek(previous, last, f64::from(previous.durations()[last]));
                self.place = Some((previous.id().clone(), *index - 1, timeline));
                self.needs_frame = true;
            }
            return;
        }
        timeline.back(&scene, now);
        self.needs_frame = true;
        self.schedule(now);
    }

    /// The current scene's start or final state, without animation.
    pub fn edge(&mut self, document: &Document, end: bool) {
        let Some(scene) = self.scene(document).cloned() else {
            return;
        };
        if let Some((_, _, timeline)) = &mut self.place {
            timeline.stop();
            if end {
                let last = scene.segments().len() - 1;
                timeline.seek(&scene, last, f64::from(scene.durations()[last]));
            } else {
                timeline.seek(&scene, 0, 0.0);
            }
        }
        self.next_tick = None;
        self.needs_frame = true;
    }

    fn schedule(&mut self, now: Instant) {
        self.needs_frame = true;
        self.next_tick = self.is_playing().then_some(now);
    }

    pub fn deadline(&self) -> Option<Instant> {
        self.next_tick
    }

    /// Advances playback to `now`, on a fixed grid so timer delays do not add up.
    pub fn tick(&mut self, document: &Document, now: Instant) {
        // The scene is borrowed from the document, not copied, on every tick (FR-008).
        let Some(scene) = self.scene(document) else {
            self.next_tick = None;
            return;
        };
        let Some((_, _, timeline)) = &mut self.place else {
            return;
        };
        match timeline.tick(scene, now) {
            Tick::Idle => self.next_tick = None,
            Tick::Moved => {
                let planned = self.next_tick.unwrap_or(now) + TICK;
                self.next_tick = Some(planned.max(now));
                self.needs_frame = true;
            }
            Tick::Finished => {
                self.next_tick = None;
                self.needs_frame = true;
            }
        }
    }

    /// Messages for the present window, including where the talk now is.
    pub fn take_outbound(&mut self, document: &Document) -> Vec<PresentServerMessage> {
        if self.connected
            && let Some((id, _, timeline)) = &self.place
            && let Some(scene) = document.scene(id)
        {
            let state = (id.clone(), timeline.index(), timeline.is_playing());
            if self.sent_state.as_ref() != Some(&state) {
                let (w, h) = document.settings().resolution;
                self.outbound.push(PresentServerMessage::PresentState {
                    resolution: [w, h],
                    scene: scene.name().to_string(),
                    segment: timeline.index() as u32 + 1,
                    segments: scene.segments().len() as u32,
                    playing: timeline.is_playing(),
                });
                self.sent_state = Some(state);
            }
        }
        std::mem::take(&mut self.outbound)
    }

    /// The next frame to render, if one is wanted and none is in flight. Only what
    /// changed since the last frame is redrawn.
    pub fn next_render<'b>(
        &mut self,
        document: &Document,
        context: &Arc<RenderContext>,
        calls_for: &dyn Fn(&SceneId) -> crate::baking::CallsNow<'b>,
    ) -> Option<RenderJob> {
        if !self.connected || self.in_flight.is_some() || !self.needs_frame {
            return None;
        }
        let width = self.device_width?;
        let (id, _, timeline) = self.place.as_ref()?;
        let scene = document.scene(id)?;
        let settings = document.shared_settings();
        let resolved = Arc::new(ff2_core::evaluate_with(
            scene,
            &settings,
            timeline.index(),
            timeline.ms(),
            &**context,
            &calls_for(id),
            &document.place_for(scene),
        ));
        self.needs_frame = false;
        self.next_seq = self.next_seq.wrapping_add(1);
        let seq = self.next_seq;
        self.in_flight = Some(seq);
        let (frame_width, frame_height) = frame_size(&settings, width);
        if self.sent_size != Some(width) {
            self.outbound.push(PresentServerMessage::FrameSize {
                width: frame_width,
                height: frame_height,
            });
            self.sent_size = Some(width);
        }
        let scale = f64::from(width) / f64::from(settings.resolution.0);
        let regions = match &self.last_frame {
            Some(last) if &last.scene == id && last.width == width => {
                Some(crate::session::changed_regions(
                    &resolved,
                    &last.resolved,
                    scale,
                    frame_width,
                    frame_height,
                ))
            }
            _ => None,
        };
        self.last_frame = Some(LastFrame {
            scene: id.clone(),
            width,
            resolved: resolved.clone(),
        });
        Some(RenderJob {
            context: context.clone(),
            seq,
            resolved,
            settings,
            target_width: width,
            regions,
        })
    }
}
