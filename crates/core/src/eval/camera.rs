//! Zoom and focus at a moment (feature 036, research R-04 and R-05).
//!
//! The zoom interpolates geometrically. When zoom and focus keys coincide, the move pivots about
//! the content point that stays still on screen, so a target heads straight for the centre.

use super::bindings::Context;
use super::*;
use crate::Expr;
use crate::model::ConstValue;
use crate::track::{Key, SegmentOrder, Span, Value, sample, sample_span};

/// Zooms closer than this count as equal: the move is a pan.
const SAME_ZOOM: f64 = 1e-6;

fn zoom_of(value: &Value) -> Option<f64> {
    value.as_number().filter(|z| *z > 0.0)
}

fn point_of(value: &Value) -> Option<(f64, f64)> {
    match value {
        Value::Point(x, y) => Some((x.to_f64(), y.to_f64())),
        _ => None,
    }
}

/// The zoom between two keys, `u` of the way: `z0·(z1/z0)^u`.
fn geometric(z0: f64, z1: f64, u: f64) -> f64 {
    z0 * (z1 / z0).powf(u)
}

/// Whether two keys sit at the same moment.
fn same_moment(a: &Key, b: &Key) -> bool {
    a.seg == b.seg && a.at == b.at
}

/// The keyed zoom and focus at `moment`, each `None` when its track has no keys.
pub(crate) fn camera_at(
    zoom_track: Option<&[Key]>,
    focus_track: Option<&[Key]>,
    order: &SegmentOrder<'_>,
    moment: Moment,
    constants: &[(String, ConstValue)],
) -> (Option<f64>, Option<(f64, f64)>) {
    let zoom_span = zoom_track.and_then(|t| sample_span(t, order, moment.segment, moment.t));
    let focus_span = focus_track.and_then(|t| sample_span(t, order, moment.segment, moment.t));
    if let (
        Some(Span::Between {
            earlier: ze,
            later: zl,
            u,
        }),
        Some(Span::Between {
            earlier: fe,
            later: fl,
            ..
        }),
    ) = (&zoom_span, &focus_span)
        && same_moment(ze, fe)
        && same_moment(zl, fl)
        && let (Some(z0), Some(z1), Some(f0), Some(f1)) = (
            zoom_of(&ze.v),
            zoom_of(&zl.v),
            point_of(&fe.v),
            point_of(&fl.v),
        )
        && (z1 - z0).abs() > SAME_ZOOM
    {
        let z = geometric(z0, z1, *u);
        // The content point drawn at the same place before and after.
        let still = |a0: f64, a1: f64| (z1 * a1 - z0 * a0) / (z1 - z0);
        let (px, py) = (still(f0.0, f1.0), still(f0.1, f1.1));
        let k = z0 / z;
        let focus = (px - k * (px - f0.0), py - k * (py - f0.1));
        return (Some(z), Some(focus));
    }
    let zoom = match zoom_span {
        Some(Span::Between { earlier, later, u }) => {
            match (zoom_of(&earlier.v), zoom_of(&later.v)) {
                (Some(z0), Some(z1)) => Some(geometric(z0, z1, u)),
                _ => zoom_of(&earlier.v),
            }
        }
        Some(Span::Hold(value)) => zoom_of(value),
        None => None,
    };
    let focus = focus_track
        .and_then(|t| sample(t, order, moment.segment, moment.t, constants))
        .and_then(|v| point_of(&v));
    (zoom, focus)
}

/// The keyed zoom and focus of a group or slide camera at a moment of `scene`, as playback
/// shows them; each `None` when its track has no keys.
pub fn camera_values(
    zoom_track: Option<&[Key]>,
    focus_track: Option<&[Key]>,
    scene: &crate::model::Scene,
    at: (usize, f64),
    constants: &[(String, ConstValue)],
) -> (Option<f64>, Option<(f64, f64)>) {
    let order = scene.segment_order();
    let moment = Moment {
        segment: at.0,
        t: at.1,
    };
    camera_at(zoom_track, focus_track, &order, moment, constants)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coord::{Coord, Ratio};
    use crate::ids::SegmentId;
    use crate::track::Ease;
    use std::collections::HashMap;

    fn key(seg: &SegmentId, at: u32, v: Value) -> Key {
        Key {
            seg: *seg,
            at,
            v,
            ease: Ease::Linear,
        }
    }

    fn zoom(z: f64) -> Value {
        Value::Number(Ratio::from_f64(z).unwrap())
    }

    fn point(x: f64, y: f64) -> Value {
        Value::Point(Coord::from_f64(x).unwrap(), Coord::from_f64(y).unwrap())
    }

    fn at(
        zooms: &[Key],
        focuses: &[Key],
        seg: &SegmentId,
        t: f64,
    ) -> (Option<f64>, Option<(f64, f64)>) {
        let order: SegmentOrder<'_> = HashMap::from([(seg, 0)]);
        let z = (!zooms.is_empty()).then_some(zooms);
        let f = (!focuses.is_empty()).then_some(focuses);
        camera_at(z, f, &order, Moment { segment: 0, t }, &[])
    }

    #[test]
    fn zoom_is_geometric() {
        let seg = SegmentId::new(1);
        let zooms = [key(&seg, 0, zoom(1.0)), key(&seg, 1000, zoom(4.0))];
        let (z, f) = at(&zooms, &[], &seg, 500.0);
        assert!((z.unwrap() - 2.0).abs() < 1e-9);
        assert_eq!(f, None);
    }

    #[test]
    fn a_coupled_move_heads_straight_for_the_centre() {
        // A target near the box edge, with the box centre at the origin.
        let seg = SegmentId::new(1);
        let target = (430.0, 230.0);
        let zooms = [key(&seg, 0, zoom(1.0)), key(&seg, 1000, zoom(8.0))];
        let focuses = [
            key(&seg, 0, point(0.0, 0.0)),
            key(&seg, 1000, point(target.0, target.1)),
        ];
        let start = target.0.hypot(target.1);
        for step in 0..=50 {
            let t = f64::from(step) * 20.0;
            let (z, f) = at(&zooms, &focuses, &seg, t);
            let (z, f) = (z.unwrap(), f.unwrap());
            let screen = (z * (target.0 - f.0), z * (target.1 - f.1));
            // On the line from the start position to the centre.
            let cross = screen.0 * target.1 - screen.1 * target.0;
            assert!(
                cross.abs() < 1e-3 * start,
                "off the line at {t}: {screen:?}"
            );
            assert!(screen.0.hypot(screen.1) <= start + 1e-6, "swung out at {t}");
        }
    }

    #[test]
    fn a_pan_is_linear() {
        let seg = SegmentId::new(1);
        let zooms = [key(&seg, 0, zoom(2.0)), key(&seg, 1000, zoom(2.0))];
        let focuses = [
            key(&seg, 0, point(0.0, 0.0)),
            key(&seg, 1000, point(100.0, 50.0)),
        ];
        let (z, f) = at(&zooms, &focuses, &seg, 250.0);
        assert_eq!(z, Some(2.0));
        assert_eq!(f, Some((25.0, 12.5)));
    }

    #[test]
    fn misaligned_keys_interpolate_independently() {
        let seg = SegmentId::new(1);
        let zooms = [key(&seg, 0, zoom(1.0)), key(&seg, 1000, zoom(4.0))];
        let focuses = [
            key(&seg, 0, point(0.0, 0.0)),
            key(&seg, 800, point(80.0, 0.0)),
        ];
        let (z, f) = at(&zooms, &focuses, &seg, 400.0);
        assert!((z.unwrap() - 4f64.powf(0.4)).abs() < 1e-9);
        assert_eq!(f, Some((40.0, 0.0)));
    }

    #[test]
    fn outside_spans_the_keys_hold() {
        let seg = SegmentId::new(1);
        let zooms = [key(&seg, 100, zoom(1.0)), key(&seg, 1000, zoom(4.0))];
        let focuses = [key(&seg, 100, point(5.0, 6.0))];
        assert_eq!(
            at(&zooms, &focuses, &seg, 0.0),
            (Some(1.0), Some((5.0, 6.0)))
        );
        assert_eq!(
            at(&zooms, &focuses, &seg, 2000.0),
            (Some(4.0), Some((5.0, 6.0)))
        );
    }
}

/// The cameras of zoom groups and of the slide, as the resolver works them out.
impl<'a, M: super::Measurer> super::Resolver<'a, M> {
    /// A zoom group's camera at this moment, as played; `None` for anything else (feature 036).
    /// Expressions override keys, and keys the stored values; the focus defaults to the centre
    /// of the box.
    pub(super) fn group_camera(&mut self, node: usize) -> Option<GroupCamera> {
        let element = self.nodes[node].element;
        let ElementKind::Group(group) = element.kind() else {
            return None;
        };
        if !group.is_zoom_group(element) {
            return None;
        }
        let animated = self.animated[node];
        let zoom = self
            .bound_number(node, PropKey::Zoom)
            .or(animated.zoom)
            .unwrap_or_else(|| group.zoom().to_f64());
        let bound_focus = match self.expr_value(node, PropKey::Focus) {
            Some(EvalValue::Point(x, y)) => Some((x, y)),
            _ => None,
        };
        let focus = bound_focus
            .or(animated.focus)
            .or_else(|| group.focus().map(|(x, y)| (x.to_f64(), y.to_f64())));
        let focus = match focus {
            Some(focus) => focus,
            None => self.size(node).center(),
        };
        Some(GroupCamera {
            zoom: if zoom > 0.0 { zoom } else { 1.0 },
            focus,
        })
    }

    /// Maps a group's content frame, where its children are placed, into its own box frame:
    /// `translate(c)·scale(z)·translate(−f)` for a zoom group, with `c` the centre of its box;
    /// identity for everything else and in a flat evaluation. Never asks for the world of the
    /// node's descendants.
    pub(super) fn content_transform(&mut self, node: usize) -> Affine {
        if self.flat {
            return Affine::IDENTITY;
        }
        let Some(GroupCamera { zoom, focus }) = self.group_camera(node) else {
            return Affine::IDENTITY;
        };
        let (cx, cy) = self.size(node).center();
        Affine::translate(cx, cy)
            .then_inner(Affine::scale(zoom, zoom))
            .then_inner(Affine::translate(-focus.0, -focus.1))
    }

    /// The slide camera's zoom and focus at this moment (feature 036): an expression, else its
    /// keys, else its stored values; the focus defaults to the slide centre. An expression that
    /// reads the camera while it is worked out gets the keyed or stored value.
    pub(super) fn slide_camera(&mut self) -> GroupCamera {
        if let Some(done) = self.slide_camera {
            return done;
        }
        let scene: &'a Scene = self.scene;
        let camera = scene.camera();
        let (w, h) = self.slide_size();
        let (keyed_zoom, keyed_focus) = camera::camera_at(
            camera.tracks.get(&Property::Zoom).map(Vec::as_slice),
            camera.tracks.get(&Property::Focus).map(Vec::as_slice),
            &self.order,
            self.moment,
            &self.settings.constants,
        );
        let mut result = GroupCamera {
            zoom: keyed_zoom.unwrap_or(camera.zoom.to_f64()),
            focus: keyed_focus
                .or(camera.focus.map(|(x, y)| (x.to_f64(), y.to_f64())))
                .unwrap_or((w / 2.0, h / 2.0)),
        };
        if self.slide_camera_busy || camera.exprs.is_empty() {
            if !self.slide_camera_busy {
                self.slide_camera = Some(result);
            }
            return result;
        }
        self.slide_camera_busy = true;
        for (key, expr) in &camera.exprs {
            let outcome = self.run_on_slide(expr, *key);
            match (key, outcome) {
                (PropKey::Zoom, Ok(EvalValue::Number(zoom))) if zoom.is_finite() => {
                    result.zoom = zoom.max(0.0001);
                }
                (PropKey::Focus, Ok(EvalValue::Point(x, y))) if x.is_finite() && y.is_finite() => {
                    result.focus = (x, y);
                }
                (_, outcome) => {
                    let problem = match outcome {
                        Err(problem) => problem,
                        Ok(value) => Problem::Type(format!(
                            "the slide camera's {} needs a {}, not a {}",
                            key.name(),
                            if *key == PropKey::Focus {
                                "point"
                            } else {
                                "number"
                            },
                            value.type_name()
                        )),
                    };
                    self.diagnostics.push(Diagnostic::Expression {
                        element: None,
                        property: format!("camera.{}", key.name()),
                        problem,
                    });
                    match expr.fallback() {
                        crate::track::Value::Number(zoom) => {
                            result.zoom = zoom.to_f64().max(0.0001)
                        }
                        crate::track::Value::Point(x, y) => result.focus = (x.to_f64(), y.to_f64()),
                        _ => {}
                    }
                }
            }
        }
        self.slide_camera_busy = false;
        self.slide_camera = Some(result);
        result
    }

    /// The slide camera's affine: slide content coordinates to drawn ones. Identity when flat
    /// and at rest.
    pub(super) fn slide_camera_affine(&mut self) -> (Affine, Option<GroupCamera>, GroupCamera) {
        let played = self.slide_camera();
        let (w, h) = self.slide_size();
        let at_rest = (played.zoom - 1.0).abs() < 1e-9
            && (played.focus.0 - w / 2.0).abs() < 1e-9
            && (played.focus.1 - h / 2.0).abs() < 1e-9;
        if self.flat || at_rest {
            return (Affine::IDENTITY, None, played);
        }
        let affine = Affine::translate(w / 2.0, h / 2.0)
            .then_inner(Affine::scale(played.zoom, played.zoom))
            .then_inner(Affine::translate(-played.focus.0, -played.focus.1));
        (affine, Some(played), played)
    }

    /// Runs a slide camera expression: in slide content coordinates, with the slide's
    /// variables in scope (feature 036).
    pub(super) fn run_on_slide(
        &mut self,
        expr: &'a Expr,
        key: PropKey,
    ) -> Result<EvalValue, Problem> {
        let context = Context {
            me: None,
            scope: None,
            space: None,
            key: Some(key),
        };
        self.run(expr, context)
    }

    /// The transform from `from`'s own coordinates into the frame `to`'s children are placed
    /// in: its content frame, which for a zoom group is behind its camera (research R-06).
    /// `None` is the slide's content.
    pub(super) fn space_transform(&mut self, from: Option<usize>, to: Option<usize>) -> Affine {
        if from == to {
            return Affine::IDENTITY;
        }
        if let Some(node) = from
            && self.nodes[node].parent == to
        {
            return self.placed_in_parent(node);
        }
        // Inside `to`: composed up the chain, so `to`'s own camera is never asked for and its
        // focus may read a descendant.
        if let (Some(node), Some(target)) = (from, to)
            && let Some(relative) = self.relative(node, target)
        {
            return relative;
        }
        let from_world = from.map_or(Affine::IDENTITY, |n| self.world(n));
        match to {
            None => from_world,
            Some(target) => {
                let inner = self.inner(target);
                inner
                    .inverse()
                    .map_or(from_world, |inverse| inverse.then_inner(from_world))
            }
        }
    }

    /// The transform from `from`'s own coordinates into `ancestor`'s content frame, composed of
    /// placements and the cameras of the groups between them; `None` when `ancestor` is not an
    /// ancestor of `from`.
    pub(super) fn relative(&mut self, from: usize, ancestor: usize) -> Option<Affine> {
        let mut at = from;
        let mut chain = Vec::new();
        loop {
            let parent = self.nodes[at].parent?;
            chain.push(at);
            if parent == ancestor {
                break;
            }
            at = parent;
        }
        let mut transform = Affine::IDENTITY;
        for (step, &node) in chain.iter().enumerate() {
            if step > 0 {
                transform = self.content_transform(node).then_inner(transform);
            }
            transform = self.placed_in_parent(node).then_inner(transform);
        }
        Some(transform)
    }
}
