//! An element's animated values at one moment.

use super::camera;
use super::*;
use crate::track::{SegmentOrder, sample};

/// An element's values at one moment.
#[derive(Clone, Copy)]
pub(super) struct Animated {
    /// Replaces the placement's two numbers: `x`, `y` or the relation's offset.
    pub(super) x: Option<f64>,
    pub(super) y: Option<f64>,
    pub(super) scale_x: f64,
    pub(super) scale_y: f64,
    pub(super) rotation: f64,
    pub(super) opacity: f64,
    /// Left, top, right and bottom clip fractions.
    pub(super) clip: [f64; 4],
    /// The pivot as fractions of the box, or a point in the element's own coordinates when an
    /// expression binds it.
    pub(super) pivot_fraction: (f64, f64),
    pub(super) pivot: Option<(f64, f64)>,
    pub(super) needs_size: bool,
    pub(super) end_x: Option<f64>,
    pub(super) end_y: Option<f64>,
    pub(super) fill: Option<Color>,
    pub(super) stroke_color: Option<Color>,
    pub(super) stroke_width: Option<f64>,
    pub(super) dash_offset: Option<f64>,
    /// A group's animated size and alignment.
    pub(super) w: Option<f64>,
    pub(super) h: Option<f64>,
    pub(super) align_x: Option<f64>,
    pub(super) align_y: Option<f64>,
    /// A zoom group's keyed zoom and focus (feature 036).
    pub(super) zoom: Option<f64>,
    pub(super) focus: Option<(f64, f64)>,
}

impl Animated {
    pub(super) fn at(
        element: &Element,
        order: &SegmentOrder<'_>,
        moment: Moment,
        settings: &Settings,
    ) -> Animated {
        let value = |property: Property| {
            element.track(property).and_then(|track| {
                sample(track, order, moment.segment, moment.t, &settings.constants)
            })
        };
        let number = |property, fallback: f64| {
            value(property)
                .and_then(|v| v.as_number())
                .unwrap_or(fallback)
        };
        let color =
            |property| value(property).and_then(|v| v.as_color().map(|c| settings.resolve(c)));
        let (zoom, focus) = if element.track(Property::Zoom).is_some()
            || element.track(Property::Focus).is_some()
        {
            camera::camera_at(
                element.track(Property::Zoom),
                element.track(Property::Focus),
                order,
                moment,
                &settings.constants,
            )
        } else {
            (None, None)
        };
        let transform = element.transform();
        let (pivot_x, pivot_y) = transform.pivot();
        let pivot_fraction = (pivot_x.to_f64(), pivot_y.to_f64());
        let bound_pivot = element.expr(PropKey::Pivot).is_some();
        let turns = !transform.is_unscaled_and_unrotated()
            || [Property::ScaleX, Property::ScaleY, Property::Rotation]
                .iter()
                .any(|p| element.tracks().contains_key(p))
            || [PropKey::ScaleX, PropKey::ScaleY, PropKey::Rotation]
                .iter()
                .any(|k| element.exprs().contains_key(k));
        Animated {
            x: value(Property::X).and_then(|v| v.as_number()),
            y: value(Property::Y).and_then(|v| v.as_number()),
            scale_x: number(Property::ScaleX, transform.scale_x().to_f64()),
            scale_y: number(Property::ScaleY, transform.scale_y().to_f64()),
            rotation: number(Property::Rotation, transform.rotation().to_f64()),
            opacity: number(Property::Opacity, transform.opacity().to_f64()),
            clip: [
                number(Property::ClipLeft, transform.clip_left().to_f64()),
                number(Property::ClipTop, transform.clip_top().to_f64()),
                number(Property::ClipRight, transform.clip_right().to_f64()),
                number(Property::ClipBottom, transform.clip_bottom().to_f64()),
            ],
            pivot_fraction,
            pivot: None,
            // A pinned path turns about its start, so it never needs its size here.
            needs_size: turns && !bound_pivot && !element.kind().is_pinned_path(),
            end_x: value(Property::EndX).and_then(|v| v.as_number()),
            end_y: value(Property::EndY).and_then(|v| v.as_number()),
            fill: color(Property::Fill),
            stroke_color: color(Property::StrokeColor),
            stroke_width: value(Property::StrokeWidth).and_then(|v| v.as_number()),
            dash_offset: value(Property::DashOffset).and_then(|v| v.as_number()),
            w: value(Property::W).and_then(|v| v.as_number()),
            h: value(Property::H).and_then(|v| v.as_number()),
            align_x: value(Property::AlignX).and_then(|v| v.as_number()),
            align_y: value(Property::AlignY).and_then(|v| v.as_number()),
            zoom,
            focus,
        }
    }

    pub(super) fn pivot_for(&self, size: Bounds) -> (f64, f64) {
        self.pivot.unwrap_or((
            size.x + self.pivot_fraction.0 * size.w,
            size.y + self.pivot_fraction.1 * size.h,
        ))
    }

    /// The transform of an element about its pivot, placed at `(x, y)`.
    pub(super) fn placed(&self, x: f64, y: f64, size: Bounds) -> Affine {
        let translate = Affine::translate(x, y);
        if self.scale_x == 1.0 && self.scale_y == 1.0 && self.rotation == 0.0 {
            return translate;
        }
        let (cx, cy) = self.pivot_for(size);
        translate
            .then_inner(Affine::translate(cx, cy))
            .then_inner(Affine::rotate_degrees(self.rotation))
            .then_inner(Affine::scale(self.scale_x, self.scale_y))
            .then_inner(Affine::translate(-cx, -cy))
    }
}
