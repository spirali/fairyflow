//! "Present from here": the present window's own place in the talk, independent of
//! the editor's playhead (research R-14). It moves through the talk as the native player does,
//! with `fairyflow_core::TalkPosition` (feature 014, R-13): inside a scene it plays exactly as the
//! editor does, and at a scene's edges Next and Back move to the neighbouring scene (FR-023).
//! It always shows the current document (R-17).

use crate::playback::{Clock, Tick};
use crate::present_protocol::{PresentClientMessage, PresentServerMessage, PresentStart};
use crate::render_worker::RenderJob;
use crate::sent::changed;
use fairyflow_core::{Document, Moved, ResolvedScene, Scene, SceneId, TalkPosition};
use fairyflow_raster::{RenderContext, frame_size};
use std::sync::Arc;
use std::time::{Duration, Instant};

const TICK: Duration = Duration::from_micros(33_333);

struct LastFrame {
    scene: SceneId,
    width: u32,
    resolved: Arc<ResolvedScene>,
}

/// What the present window was last sent. The default is a new window's: nothing yet.
#[derive(Default)]
struct Sent {
    /// The device width its frame size was worked out for.
    size: Option<u32>,
    /// The scene, segment and whether it plays.
    state: Option<(SceneId, usize, bool)>,
}

/// The present window's state. Session-only: never saved, never an undo step.
#[derive(Default)]
pub struct PresentSession {
    connected: bool,
    /// The presented scene, and the place in the talk, which keeps its position in the list.
    place: Option<(SceneId, TalkPosition)>,
    clock: Clock,
    /// The device width the window asked for.
    device_width: Option<u32>,
    in_flight: Option<u32>,
    needs_frame: bool,
    last_frame: Option<LastFrame>,
    next_seq: u32,
    next_tick: Option<Instant>,
    sent: Sent,
    outbound: Vec<PresentServerMessage>,
}

impl PresentSession {
    /// The presented scene, segment position and milliseconds into it.
    pub fn moment(&self) -> Option<(&SceneId, usize, f64)> {
        self.place
            .as_ref()
            .map(|(id, p)| (id, p.timeline.index(), p.timeline.ms()))
    }

    pub fn is_playing(&self) -> bool {
        self.place
            .as_ref()
            .is_some_and(|(_, p)| p.timeline.is_playing())
    }

    /// Starts (or restarts) presenting from the editor's scene and playhead segment: at the stop
    /// before that segment, so Next plays it.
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
        let mut position = TalkPosition::at(scenes, index);
        position.timeline.seek_stop_before(scene, segment);
        self.place = Some((scene.id().clone(), position));
        self.next_tick = None;
        self.force_full();
    }

    pub fn connected(&mut self) {
        self.connected = true;
        self.in_flight = None;
        self.sent = Default::default();
        self.outbound.clear();
        self.force_full();
    }

    pub fn disconnected(&mut self) {
        self.connected = false;
        self.in_flight = None;
        self.next_tick = None;
        if let Some((_, position)) = &mut self.place {
            position.timeline.stop();
        }
    }

    /// Asks for a whole new frame, as after an image reload.
    pub fn force_full(&mut self) {
        self.last_frame = None;
        self.needs_frame = true;
    }

    /// The document changed: show it at the same moment, keeping to a scene that exists.
    pub fn document_changed(&mut self, document: &Document) {
        let Some((id, position)) = &mut self.place else {
            return;
        };
        let scenes = document.scenes();
        match scenes.iter().position(|s| s.id() == id) {
            Some(index) => position.scene = index,
            None => {
                // The scene now in its place, or the last one.
                *position = TalkPosition::at(scenes, position.scene);
                *id = scenes[position.scene].id().clone();
            }
        }
        position.timeline.settle(&scenes[position.scene]);
        self.needs_frame = true;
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
        let now_ms = self.clock.ms(now);
        if self.step(document, |at, scenes| at.next(scenes, now_ms)) == Moved::Within {
            self.schedule(now);
        }
    }

    /// Plays the previous segment in reverse, or opens the previous scene at its end.
    pub fn back(&mut self, document: &Document, now: Instant) {
        let now_ms = self.clock.ms(now);
        if self.step(document, |at, scenes| at.back(scenes, now_ms)) == Moved::Within {
            self.schedule(now);
        }
    }

    /// The current scene's start or final state, without animation.
    pub fn edge(&mut self, document: &Document, end: bool) {
        let moved = self.step(document, |at, scenes| {
            if end {
                at.end_scene(scenes);
            } else {
                at.home_scene(scenes);
            }
            Moved::Within
        });
        if moved == Moved::Within {
            self.next_tick = None;
            self.needs_frame = true;
        }
    }

    /// Runs `command` on the place in the talk, and follows it to another scene.
    fn step(
        &mut self,
        document: &Document,
        command: impl FnOnce(&mut TalkPosition, &[Scene]) -> Moved,
    ) -> Moved {
        let scenes = document.scenes();
        let Some((id, position)) = &mut self.place else {
            return Moved::Nowhere;
        };
        // `document_changed` follows every edit, so the index names the presented scene.
        if scenes.get(position.scene).is_none_or(|s| s.id() != id) {
            return Moved::Nowhere;
        }
        let moved = command(position, scenes);
        if moved == Moved::Scene {
            *id = scenes[position.scene].id().clone();
            self.needs_frame = true;
        }
        moved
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
        let now_ms = self.clock.ms(now);
        let Some((id, position)) = &mut self.place else {
            self.next_tick = None;
            return;
        };
        let Some(scene) = document.scene(id) else {
            self.next_tick = None;
            return;
        };
        match position.timeline.tick(scene, now_ms) {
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
    pub fn take_outbound(
        &mut self,
        document: &Document,
        project_name: &str,
    ) -> Vec<PresentServerMessage> {
        if self.connected
            && let Some((id, position)) = &self.place
            && let Some(scene) = document.scene(id)
        {
            let timeline = &position.timeline;
            let state = (id.clone(), timeline.index(), timeline.is_playing());
            if changed(&mut self.sent.state, &state) {
                let (w, h) = document.settings().resolution;
                self.outbound.push(PresentServerMessage::PresentState {
                    resolution: [w, h],
                    project_name: project_name.to_string(),
                    scene: scene.name().to_string(),
                    segment: timeline.index() as u32 + 1,
                    segments: scene.segments().len() as u32,
                    playing: timeline.is_playing(),
                });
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
        let (id, position) = self.place.as_ref()?;
        let timeline = &position.timeline;
        let scene = document.scene(id)?;
        let settings = document.shared_settings();
        let resolved = Arc::new(fairyflow_core::evaluate_with(
            scene,
            &settings,
            timeline.index(),
            timeline.ms(),
            &**context,
            &calls_for(id),
            &document.place_for(scene),
            false,
        ));
        self.needs_frame = false;
        self.next_seq = self.next_seq.wrapping_add(1);
        let seq = self.next_seq;
        self.in_flight = Some(seq);
        let (frame_width, frame_height) = frame_size(&settings, width);
        if changed(&mut self.sent.size, &width) {
            self.outbound.push(PresentServerMessage::FrameSize {
                width: frame_width,
                height: frame_height,
            });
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
