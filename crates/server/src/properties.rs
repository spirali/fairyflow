//! What the properties panel shows (research R-03): a projection of the selection built from
//! the document and the evaluated scene, so the browser keeps no scene model.

use crate::panel::{color_ref_text, parent_content_size, parent_of};
use crate::protocol::{
    ChildPlacement, ChildRow, Fade, GroupView, KindCount, LifetimeView, MultiView, PanelTab,
    PanelView, PositionView, PropertyRow, RelationError, RelationView, RowState, RowValue,
    SegmentRef, SingleView, StripState,
};
use ff2_core::eval::{Diagnostic, ResolvedKind};
use ff2_core::model::{ElementKind, Part, Placement, Reference, Relative};
use ff2_core::timeline::value_at;
use ff2_core::track::{Property, Value};
use ff2_core::{Direction, Element, ElementId, Length, ResolvedScene, Scene};

/// Everything the projection reads.
pub struct PanelInput<'a> {
    pub scene: &'a Scene,
    pub resolved: &'a ResolvedScene,
    pub selection: &'a [ElementId],
    /// The playhead's segment position and milliseconds.
    pub playhead: (usize, f64),
    pub resolution: (f64, f64),
    pub playing: bool,
    pub busy: bool,
    /// The project colors, for showing named colors and sampling transitions between them.
    pub colors: &'a [(String, ff2_core::Color)],
}

const FIXED_ANCHORS: [&str; 10] = [
    "top_left",
    "top",
    "top_right",
    "left",
    "center",
    "right",
    "bottom_left",
    "bottom",
    "bottom_right",
    "baseline",
];

/// What the tree calls an element: a group with a direction is a row or a column.
pub fn shown_kind(kind: &ElementKind) -> &'static str {
    match kind {
        ElementKind::Group(group) => match group.direction() {
            Some(Direction::Row) => "row",
            Some(Direction::Column) => "column",
            None => "group",
        },
        other => other.name(),
    }
}

/// Two decimals, as files store values.
fn round2(value: f64) -> f64 {
    let rounded = (value * 100.0).round() / 100.0;
    if rounded == 0.0 { 0.0 } else { rounded }
}

fn round4(value: f64) -> f64 {
    let rounded = (value * 10_000.0).round() / 10_000.0;
    if rounded == 0.0 { 0.0 } else { rounded }
}

struct Ctx<'a> {
    input: &'a PanelInput<'a>,
}

impl Ctx<'_> {
    fn scene(&self) -> &Scene {
        self.input.scene
    }

    fn at(&self) -> (usize, f64) {
        self.input.playhead
    }

    fn number(&self, element: &Element, property: Property) -> f64 {
        value_at(
            self.scene(),
            element,
            property,
            self.at(),
            self.input.colors,
        )
        .as_number()
        .unwrap_or_default()
    }

    fn color(&self, element: &Element, property: Property) -> Option<String> {
        match value_at(
            self.scene(),
            element,
            property,
            self.at(),
            self.input.colors,
        ) {
            Value::Color(color) => Some(color_ref_text(&color)),
            _ => None,
        }
    }

    /// The state of one or more tracks at the playhead, and their key count.
    fn state(&self, element: &Element, properties: &[Property]) -> (RowState, u32) {
        let (index, ms) = self.at();
        let segment = self.scene().segments().get(index).map(|s| s.id().clone());
        let mut keys = 0u32;
        let mut on_key = false;
        for property in properties {
            if let Some(track) = element.track(*property) {
                keys += track.len() as u32;
                on_key |= track.iter().any(|key| {
                    Some(&key.seg) == segment.as_ref() && (f64::from(key.at) - ms).abs() < 0.5
                });
            }
        }
        let state = if keys == 0 {
            RowState::Static
        } else if on_key {
            RowState::OnKey
        } else {
            RowState::Interpolated
        };
        (state, keys)
    }
}

fn row(member: &str, label: &str, section: &str, value: RowValue) -> PropertyRow {
    PropertyRow {
        member: member.to_string(),
        label: label.to_string(),
        section: section.to_string(),
        tab: PanelTab::Position,
        value,
        state: RowState::Static,
        keys: 0,
        hint: None,
        editable: true,
        optional: false,
        units: Vec::new(),
        problem: None,
    }
}

fn animated(mut row: PropertyRow, (state, keys): (RowState, u32)) -> PropertyRow {
    row.state = state;
    row.keys = keys;
    row
}

fn number_row(member: &str, label: &str, section: &str, value: f64) -> PropertyRow {
    row(
        member,
        label,
        section,
        RowValue::Number {
            value: round2(value),
        },
    )
}

/// A width or height: pixels now, plus its relative form.
fn length_row(
    member: &str,
    length: Option<Length>,
    px: f64,
    optional: bool,
    relative_allowed: bool,
) -> PropertyRow {
    let label = member;
    let value = match length {
        None if optional => RowValue::Off,
        Some(Length::Rel { fraction, offset }) => {
            let (f, o) = (fraction.to_f64(), offset.to_f64());
            let fill = (f - 1.0).abs() < 1e-9 && o == 0.0;
            RowValue::Length {
                px: round2(px),
                rel: (!fill).then_some([round4(f), round2(o)]),
                fill,
            }
        }
        _ => RowValue::Length {
            px: round2(px),
            rel: None,
            fill: false,
        },
    };
    let mut result = row(member, label, "size", value);
    result.optional = optional;
    result.hint = match length {
        None => Some(format!("auto · {} px", round2(px))),
        Some(Length::Rel { .. }) => Some(format!("= {} px", round2(px))),
        Some(Length::Px(_)) => None,
    };
    if relative_allowed {
        result.units = vec!["px".into(), "fill".into(), "relative".into()];
    }
    result
}

fn stroke_row(ctx: &Ctx<'_>, element: &Element, present: bool, optional: bool) -> PropertyRow {
    let value = if present {
        RowValue::Stroke {
            color: ctx
                .color(element, Property::StrokeColor)
                .unwrap_or_else(|| "#000000".into()),
            width: round2(ctx.number(element, Property::StrokeWidth)),
        }
    } else {
        RowValue::Off
    };
    let mut result = animated(
        row("stroke", "stroke", "appearance", value),
        ctx.state(element, &[Property::StrokeColor, Property::StrokeWidth]),
    );
    result.optional = optional;
    result
}

fn fill_row(ctx: &Ctx<'_>, element: &Element, present: bool, optional: bool) -> PropertyRow {
    let value = match (present, ctx.color(element, Property::Fill)) {
        (true, Some(color)) => RowValue::Color { value: color },
        _ => RowValue::Off,
    };
    let mut result = animated(
        row("fill", "fill", "appearance", value),
        ctx.state(element, &[Property::Fill]),
    );
    result.optional = optional;
    result
}

fn head_row(member: &str, label: &str, head: ff2_core::Head) -> PropertyRow {
    row(
        member,
        label,
        "appearance",
        RowValue::Head {
            style: head.style.name().to_string(),
            size: round2(head.size.to_f64()),
        },
    )
}

/// The style rows of a text or code element: every value concrete (feature 015, FR-001).
fn style_rows(ctx: &Ctx<'_>, element: &Element, style: &ff2_core::TextStyle) -> Vec<PropertyRow> {
    // A font that was not found is shown at the font field (feature 015, FR-016).
    let mut font = text_row("font", Some(&style.font), "");
    font.problem = ctx.input.resolved.diagnostics.iter().find_map(|d| match d {
        Diagnostic::MissingFont {
            element: Some(id),
            font: name,
        } if id == element.id() && *name == style.font => Some(d.to_string()),
        _ => None,
    });
    vec![
        font,
        number_row("size", "size", "appearance", style.size.to_f64()),
        number_row("weight", "weight", "appearance", f64::from(style.weight)),
        row(
            "italic",
            "italic",
            "appearance",
            RowValue::Bool {
                value: style.italic,
            },
        ),
        row(
            "color",
            "color",
            "appearance",
            RowValue::Color {
                value: color_ref_text(&style.color),
            },
        ),
    ]
}

fn text_row(member: &str, value: Option<&str>, default_hint: &str) -> PropertyRow {
    let mut result = row(
        member,
        member,
        "appearance",
        match value {
            Some(text) => RowValue::Text {
                value: text.to_string(),
            },
            None => RowValue::Off,
        },
    );
    if value.is_none() {
        result.hint = Some(default_hint.to_string());
    }
    result
}

/// Whether the element's parent lays it out (a row or column).
fn in_run(scene: &Scene, id: &ElementId) -> Option<(ElementId, Direction)> {
    let parent = parent_of(scene, id)?;
    match parent.kind() {
        ElementKind::Group(group) => group.direction().map(|d| (parent.id().clone(), d)),
        _ => None,
    }
}

fn reference_text(reference: &Reference) -> String {
    match reference {
        Reference::Slide => "slide".to_string(),
        Reference::Element { id, part: None } => id.to_string(),
        Reference::Element {
            id,
            part: Some(Part::Tag(tag)),
        } => format!("{id} › «{tag}»"),
        Reference::Element {
            id,
            part: Some(Part::Lines(first, last)),
        } if first == last => format!("{id} › line {first}"),
        Reference::Element {
            id,
            part: Some(Part::Lines(first, last)),
        } => format!("{id} › lines {first}–{last}"),
    }
}

fn relation_view(
    ctx: &Ctx<'_>,
    element: &Element,
    relative: &Relative,
    own: Option<&str>,
    offset_properties: [Property; 2],
) -> RelationView {
    let dx = ctx.number(element, offset_properties[0]);
    let dy = ctx.number(element, offset_properties[1]);
    let coord = |v: f64| ff2_core::Coord::from_f64(v).unwrap_or(ff2_core::Coord::ZERO);
    let expression = crate::path_ends::anchor_expression(
        &relative.reference,
        relative.anchor,
        coord(dx),
        coord(dy),
    );
    let target_is_arrow = relative
        .reference
        .element_id()
        .and_then(|id| ctx.scene().element(id))
        .is_some_and(
            |target| matches!(target.kind(), ElementKind::Path(path) if !path.shape().is_closed()),
        );
    let mut allowed: Vec<String> = FIXED_ANCHORS.iter().map(|a| a.to_string()).collect();
    if target_is_arrow {
        allowed.push("start".into());
        allowed.push("end".into());
    }
    let dead = relative.reference.element_id().is_some_and(|target| {
        ctx.input.resolved.diagnostics.iter().any(|d| {
            matches!(d, Diagnostic::DeadReference { element: e, target: t }
                if e == element.id() && t == target)
        })
    });
    let (offset_state, _) = ctx.state(element, &offset_properties);
    RelationView {
        own_anchor: own.map_or_else(
            || {
                let own = crate::path_ends::named_anchor(relative.own_anchor);
                crate::path_ends::anchor_member(own).into_owned()
            },
            str::to_string,
        ),
        reference: reference_text(&relative.reference),
        reference_expression: crate::path_ends::reference_expression(&relative.reference),
        reference_id: relative.reference.element_id().map(ToString::to_string),
        anchor: crate::path_ends::anchor_member(crate::path_ends::named_anchor(relative.anchor))
            .into_owned(),
        allowed_anchors: allowed,
        offset: [round2(dx), round2(dy)],
        offset_state,
        expression,
        error: dead.then_some(RelationError::DeadReference),
    }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-4
}

/// Fades read back from opacity keys (research R-07), with the console's rules.
pub fn fades(scene: &Scene, element: &Element) -> (Fade, Fade) {
    use ff2_core::timeline::{FadeSide, FadeState, fade_state};
    let convert = |state| match state {
        FadeState::None => Fade::None,
        FadeState::Ms(ms) => Fade::Seconds {
            value: f64::from(ms) / 1000.0,
        },
        FadeState::Custom => Fade::Custom,
    };
    (
        convert(fade_state(scene, element, FadeSide::In)),
        convert(fade_state(scene, element, FadeSide::Out)),
    )
}

fn lifetime_view(ctx: &Ctx<'_>, element: &Element) -> LifetimeView {
    let scene = ctx.scene();
    let cue = |index: usize| {
        scene
            .segments()
            .get(index)
            .and_then(|s| s.cue().map(str::to_string))
    };
    let index_of = |id: &Option<ff2_core::SegmentId>| {
        id.as_ref()
            .and_then(|id| scene.segment_index(id))
            .map(|i| SegmentRef {
                index: i as u32,
                cue: cue(i),
            })
    };
    let lifetime = element.lifetime();
    let (fade_in, fade_out) = fades(scene, element);
    LifetimeView {
        born: index_of(&lifetime.from),
        dies: index_of(&lifetime.to),
        fade_in,
        fade_out,
        segments: (0..scene.segments().len())
            .map(|i| SegmentRef {
                index: i as u32,
                cue: cue(i),
            })
            .collect(),
        playhead_segment: ctx.at().0 as u32,
    }
}

fn group_view(
    ctx: &Ctx<'_>,
    element: &Element,
    group: &ff2_core::model::Group,
    px: (f64, f64),
) -> GroupView {
    let direction = match group.direction() {
        Some(Direction::Row) => "row",
        Some(Direction::Column) => "column",
        None => "none",
    };
    let (fx, fy) = (
        ctx.number(element, Property::AlignX),
        ctx.number(element, Property::AlignY),
    );
    let w_state = ctx.state(element, &[Property::W]);
    let h_state = ctx.state(element, &[Property::H]);
    let mut align = animated(
        row(
            "align",
            "align",
            "layout",
            RowValue::Pair {
                value: [round4(fx), round4(fy)],
            },
        ),
        ctx.state(element, &[Property::AlignX, Property::AlignY]),
    );
    align.section = "layout".into();
    let runs = group.direction().is_some();
    GroupView {
        direction: direction.to_string(),
        w: animated(length_row("w", group.w(), px.0, true, true), w_state),
        h: animated(length_row("h", group.h(), px.1, true, true), h_state),
        padding: number_row("padding", "padding", "layout", group.padding().to_f64()),
        align,
        gap: runs.then(|| number_row("gap", "gap", "layout", group.gap().to_f64())),
        reserve: runs.then(|| {
            row(
                "reserve",
                "reserve",
                "layout",
                RowValue::Bool {
                    value: group.reserve(),
                },
            )
        }),
        children: element
            .children()
            .iter()
            .map(|child| ChildRow {
                id: child.id().to_string(),
                name: child.name().map(str::to_string),
                kind: shown_kind(child.kind()).to_string(),
            })
            .collect(),
    }
}

/// The fractions of a box an anchor is at, for the anchors every box has.
fn anchor_fractions(anchor: ff2_core::model::Anchor) -> Option<(f64, f64)> {
    use ff2_core::model::Anchor;
    Some(match anchor {
        Anchor::TopLeft => (0.0, 0.0),
        Anchor::Top => (0.5, 0.0),
        Anchor::TopRight => (1.0, 0.0),
        Anchor::Left => (0.0, 0.5),
        Anchor::Center => (0.5, 0.5),
        Anchor::Right => (1.0, 0.5),
        Anchor::BottomLeft => (0.0, 1.0),
        Anchor::Bottom => (0.5, 1.0),
        Anchor::BottomRight => (1.0, 1.0),
        Anchor::Fraction(fx, fy) => (fx.to_f64(), fy.to_f64()),
        Anchor::Baseline | Anchor::Start | Anchor::End => return None,
    })
}

/// The alignment a relation amounts to, as `align_to` writes it: the same point of both boxes
/// with no offset. Its fractions, and what it aligns inside.
fn relation_alignment(element: &Element) -> Option<([f64; 2], String)> {
    let Placement::Relative(relative) = element.placement() else {
        return None;
    };
    let own = anchor_fractions(relative.own_anchor)?;
    let target = anchor_fractions(relative.anchor)?;
    let same = close(own.0, target.0) && close(own.1, target.1);
    let no_offset = relative.dx.to_f64() == 0.0 && relative.dy.to_f64() == 0.0;
    (same && no_offset).then(|| {
        (
            [round4(own.0), round4(own.1)],
            crate::path_ends::reference_expression(&relative.reference),
        )
    })
}

fn child_placement(scene: &Scene, element: &Element) -> Option<ChildPlacement> {
    let aligned = relation_alignment(element);
    let Some(parent) = parent_of(scene, element.id()) else {
        // At the top level the parent is the slide, which always has a size. Arrows are placed
        // by their ends instead.
        if matches!(element.kind(), ElementKind::Path(p) if p.is_pinned()) {
            return None;
        }
        return Some(ChildPlacement {
            parent: "slide".into(),
            mode: "explicit".into(),
            cross_axis: None,
            cross: None,
            align_self: aligned.as_ref().map(|(fractions, _)| *fractions),
            parent_sized: true,
            aligned_to: aligned.map(|(_, to)| to),
        });
    };
    let ElementKind::Group(group) = parent.kind() else {
        return None;
    };
    let own = match element.placement() {
        Placement::Auto { align } => *align,
        _ => None,
    };
    let sized = group.w().is_some() && group.h().is_some();
    if let Some(direction) = group.direction() {
        let fraction = own.map(|(fx, fy)| match direction {
            Direction::Column => fx.to_f64(),
            Direction::Row => fy.to_f64(),
        });
        let cross_axis = match fraction {
            None => "group",
            Some(f) if close(f, 0.0) => "start",
            Some(f) if close(f, 0.5) => "center",
            Some(f) if close(f, 1.0) => "end",
            Some(_) => "custom",
        };
        return Some(ChildPlacement {
            parent: parent.id().to_string(),
            mode: "in_run".into(),
            cross_axis: Some(cross_axis.into()),
            cross: Some(
                match direction {
                    Direction::Column => "x",
                    Direction::Row => "y",
                }
                .into(),
            ),
            align_self: None,
            parent_sized: sized,
            aligned_to: None,
        });
    }
    let automatic = matches!(element.placement(), Placement::Auto { .. });
    Some(ChildPlacement {
        parent: parent.id().to_string(),
        mode: if automatic { "automatic" } else { "explicit" }.into(),
        cross_axis: None,
        cross: None,
        align_self: own
            .map(|(fx, fy)| [round4(fx.to_f64()), round4(fy.to_f64())])
            .or_else(|| aligned.as_ref().map(|(fractions, _)| *fractions)),
        parent_sized: sized,
        aligned_to: aligned.map(|(_, to)| to),
    })
}

/// The rows of one element and how its position is defined.
fn element_rows(ctx: &Ctx<'_>, element: &Element) -> (Vec<PropertyRow>, PositionView) {
    let scene = ctx.scene();
    let resolved = ctx.input.resolved.get(element.id());
    let (slide_x, slide_y) = resolved.map(|r| r.slide_position()).unwrap_or_default();
    let px = resolved
        .map(|r| (r.local_bounds.w, r.local_bounds.h))
        .unwrap_or_default();
    let run = in_run(scene, element.id());
    let mut rows = Vec::new();

    // Position.
    let (mode, relation) = match element.placement() {
        Placement::Relative(relative) => (
            "relation",
            Some(relation_view(
                ctx,
                element,
                relative,
                None,
                [Property::X, Property::Y],
            )),
        ),
        Placement::Auto { .. } if run.is_none() => ("automatic", None),
        _ if run.is_some() => ("in_run", None),
        _ => ("absolute", None),
    };
    for (member, value, property) in [("x", slide_x, Property::X), ("y", slide_y, Property::Y)] {
        let own = ctx.state(element, &[property]);
        let state = match mode {
            "relation" if relation.as_ref().is_some_and(|r| r.error.is_some()) => {
                (RowState::ErrorDeadRef, own.1)
            }
            "relation" => (RowState::Relation, own.1),
            "automatic" => (RowState::Automatic, 0),
            "in_run" => (RowState::Static, 0),
            _ => own,
        };
        let mut position = animated(number_row(member, member, "position", value), state);
        if let Some((parent, _)) = &run {
            position.editable = false;
            position.hint = Some(format!("placed by {parent}"));
        } else if mode == "automatic" {
            position.hint = Some("automatic".into());
        }
        rows.push(position);
    }
    let mut end_relation = None;

    // Size and appearance, by kind.
    match element.kind() {
        ElementKind::Rect(rect) => {
            rows.push(length_row("w", Some(rect.w()), px.0, false, true));
            rows.push(length_row("h", Some(rect.h()), px.1, false, true));
            rows.push(fill_row(ctx, element, rect.fill().is_some(), true));
            rows.push(stroke_row(ctx, element, rect.stroke().is_some(), true));
            rows.push(number_row(
                "corner_radius",
                "radius",
                "appearance",
                rect.corner_radius().to_f64(),
            ));
        }
        ElementKind::Ellipse(ellipse) => {
            rows.push(length_row("w", Some(ellipse.w()), px.0, false, true));
            rows.push(length_row("h", Some(ellipse.h()), px.1, false, true));
            rows.push(fill_row(ctx, element, ellipse.fill().is_some(), true));
            rows.push(stroke_row(ctx, element, ellipse.stroke().is_some(), true));
        }
        ElementKind::Image(image) => {
            let mut path = row(
                "path",
                "file",
                "appearance",
                RowValue::Text {
                    value: image.path().to_string(),
                },
            );
            path.section = "size".into();
            rows.push(path);
            for (member, length, size) in [("w", image.w(), px.0), ("h", image.h(), px.1)] {
                let mut size_row = length_row(member, length, size, false, true);
                if length.is_none() {
                    size_row.value = RowValue::Length {
                        px: round2(size),
                        rel: None,
                        fill: false,
                    };
                    size_row.state = RowState::Automatic;
                    size_row.hint = Some("automatic".into());
                }
                rows.push(size_row);
            }
        }
        ElementKind::Text(text) => {
            rows.extend(style_rows(ctx, element, &text.style()));
        }
        ElementKind::Code(code) => {
            rows.extend(style_rows(ctx, element, &code.style()));
            rows.push(text_row("theme", Some(code.theme()), ""));
            // "language" does not fit the 52 px label column (feature 012 review).
            let mut language = text_row("language", Some(code.language()), "");
            language.label = "lang".to_string();
            rows.push(language);
        }
        ElementKind::Path(path) => {
            rows.push(fill_row(ctx, element, path.fill().is_some(), true));
            rows.push(stroke_row(ctx, element, path.stroke().is_some(), true));
            rows.push(row(
                "closed",
                "closed",
                "appearance",
                RowValue::Bool {
                    value: path.shape().is_closed(),
                },
            ));
            // A closed path keeps its heads but draws none (design addendum: "open paths only").
            for (member, label, head) in [
                ("start_head", "start", path.start_head()),
                ("end_head", "end", path.end_head()),
            ] {
                let mut head_row = head_row(member, label, head);
                if path.shape().is_closed() {
                    head_row.value = RowValue::Off;
                    head_row.editable = false;
                    head_row.hint = Some("open paths only".to_string());
                }
                rows.push(head_row);
            }
        }
        _ => {}
    }
    // An open path's end and gaps (feature 012: every open path; `end_gap` once the end is
    // fixed or attached).
    if let ElementKind::Path(arrow) = element.kind()
        && !arrow.shape().is_closed()
    {
        let end_point = match resolved.map(|r| (&r.kind, r.transform)) {
            Some((
                ResolvedKind::Path {
                    ends: Some(ends), ..
                },
                transform,
            )) => transform.apply(ends.end.0, ends.end.1),
            _ => (slide_x, slide_y),
        };
        let end_state = ctx.state(element, &[Property::EndX, Property::EndY]);
        let mut end_row = row(
            "end",
            "end",
            "position",
            RowValue::Pair {
                value: [round2(end_point.0), round2(end_point.1)],
            },
        );
        match arrow.end().map(|end| &end.placement) {
            Some(Placement::Relative(relative)) => {
                let view = relation_view(
                    ctx,
                    element,
                    relative,
                    Some("end"),
                    [Property::EndX, Property::EndY],
                );
                end_row.state = if view.error.is_some() {
                    RowState::ErrorDeadRef
                } else {
                    RowState::Relation
                };
                end_row.keys = end_state.1;
                end_relation = Some(view);
            }
            _ => end_row = animated(end_row, end_state),
        }
        rows.push(end_row);
        rows.push(number_row(
            "start_gap",
            "gap ‹",
            "appearance",
            arrow.start_gap().to_f64(),
        ));
        if let Some(path_end) = arrow.end() {
            rows.push(number_row(
                "end_gap",
                "gap ›",
                "appearance",
                path_end.gap.to_f64(),
            ));
        }
    }

    // Transform.
    let sx = ctx.number(element, Property::ScaleX);
    let sy = ctx.number(element, Property::ScaleY);
    let scale_value = if close(sx, sy) {
        RowValue::Number { value: round4(sx) }
    } else {
        RowValue::Pair {
            value: [round4(sx), round4(sy)],
        }
    };
    rows.push(animated(
        row("scale", "scale", "transform", scale_value),
        ctx.state(element, &[Property::ScaleX, Property::ScaleY]),
    ));
    rows.push(animated(
        number_row(
            "rotation",
            "rotate",
            "transform",
            ctx.number(element, Property::Rotation),
        ),
        ctx.state(element, &[Property::Rotation]),
    ));
    let opacity = ctx.number(element, Property::Opacity);
    let mut opacity_row = animated(
        row(
            "opacity",
            "opacity",
            "transform",
            RowValue::Number {
                value: round4(opacity),
            },
        ),
        ctx.state(element, &[Property::Opacity]),
    );
    opacity_row.hint = Some(format!("{}%", (opacity * 100.0).round()));
    rows.push(opacity_row);
    let pivot = element.transform().pivot().and_then(|(x, y)| {
        resolved.map(|r| {
            let (px, py) = r.transform.apply(x.to_f64(), y.to_f64());
            [round2(px), round2(py)]
        })
    });
    let mut pivot_row = row(
        "pivot",
        "pivot",
        "transform",
        pivot.map_or(RowValue::Off, |value| RowValue::Pair { value }),
    );
    pivot_row.optional = true;
    if pivot.is_none() {
        pivot_row.hint = Some("center".into());
    }
    rows.push(pivot_row);

    if ctx.input.playing {
        for row in &mut rows {
            row.editable = false;
        }
    }
    (
        rows,
        PositionView {
            mode: mode.to_string(),
            relation,
            end_relation,
        },
    )
}

/// The tab a row goes in (research R-11): position, size and transform in Position; fill, stroke,
/// corners, heads, gaps and text styling in Style; a code element's language in Text; an image's
/// file in Image.
fn tab_of(member: &str, kind: &ElementKind) -> PanelTab {
    match (member, kind) {
        ("language", _) => PanelTab::Text,
        ("path", ElementKind::Image(_)) => PanelTab::Image,
        (
            "fill" | "stroke" | "corner_radius" | "closed" | "start_head" | "end_head"
            | "start_gap" | "end_gap" | "font" | "color" | "theme" | "weight" | "italic",
            _,
        ) => PanelTab::Style,
        ("size", ElementKind::Text(_) | ElementKind::Code(_)) => PanelTab::Style,
        _ => PanelTab::Position,
    }
}

/// The tabs an element of this kind shows, in order (FR-011).
fn tabs_of(kind: &ElementKind) -> Vec<PanelTab> {
    match kind {
        ElementKind::Text(_) | ElementKind::Code(_) => vec![
            PanelTab::Text,
            PanelTab::Position,
            PanelTab::Style,
            PanelTab::Lifetime,
        ],
        ElementKind::Rect(_) | ElementKind::Ellipse(_) | ElementKind::Path(_) => {
            vec![PanelTab::Position, PanelTab::Style, PanelTab::Lifetime]
        }
        ElementKind::Image(_) => vec![PanelTab::Position, PanelTab::Image, PanelTab::Lifetime],
        ElementKind::Group(_) => vec![PanelTab::Position, PanelTab::Layout, PanelTab::Lifetime],
    }
}

fn with_tabs(mut rows: Vec<PropertyRow>, kind: &ElementKind) -> Vec<PropertyRow> {
    for row in &mut rows {
        row.tab = tab_of(&row.member, kind);
    }
    rows
}

fn single_view(ctx: &Ctx<'_>, element: &Element) -> SingleView {
    let scene = ctx.scene();
    let (rows, position) = element_rows(ctx, element);
    let rows = with_tabs(rows, element.kind());
    let source = match element.kind() {
        ElementKind::Text(text) => Some(text.markup().to_string()),
        ElementKind::Code(code) => Some(code.source().to_string()),
        _ => None,
    };
    let resolved = ctx.input.resolved.get(element.id());
    let px = resolved
        .map(|r| (r.local_bounds.w, r.local_bounds.h))
        .unwrap_or_default();
    let group = match element.kind() {
        ElementKind::Group(group) => {
            let mut view = group_view(ctx, element, group, px);
            if ctx.input.playing {
                for row in [&mut view.w, &mut view.h, &mut view.padding, &mut view.align] {
                    row.editable = false;
                }
            }
            Some(view)
        }
        _ => None,
    };
    SingleView {
        id: element.id().to_string(),
        name: element.name().map(str::to_string),
        kind: shown_kind(element.kind()).to_string(),
        alive: resolved.is_none_or(|r| r.alive),
        tabs: tabs_of(element.kind()),
        source,
        rows,
        position,
        lifetime: lifetime_view(ctx, element),
        group,
        child: child_placement(scene, element),
    }
}

fn multi_view(ctx: &Ctx<'_>, elements: &[&Element]) -> MultiView {
    let scene = ctx.scene();
    let mut kinds: Vec<KindCount> = Vec::new();
    for element in elements {
        let kind = shown_kind(element.kind());
        match kinds.iter_mut().find(|k| k.kind == kind) {
            Some(entry) => entry.count += 1,
            None => kinds.push(KindCount {
                kind: kind.to_string(),
                count: 1,
            }),
        }
    }
    let all_rows: Vec<Vec<PropertyRow>> = elements
        .iter()
        .map(|e| with_tabs(element_rows(ctx, e).0, e.kind()))
        .collect();
    let mut rows = Vec::new();
    if let Some((first, rest)) = all_rows.split_first() {
        for candidate in first {
            if matches!(candidate.member.as_str(), "x" | "y" | "end" | "pivot") {
                continue;
            }
            let others: Option<Vec<&PropertyRow>> = rest
                .iter()
                .map(|rows| {
                    rows.iter().find(|r| {
                        r.member == candidate.member && same_kind(&r.value, &candidate.value)
                    })
                })
                .collect();
            let Some(others) = others else {
                continue;
            };
            let mut shared = candidate.clone();
            shared.hint = None;
            if others.iter().any(|other| other.value != candidate.value) {
                shared.value = RowValue::Mixed;
                shared.state = RowState::Mixed;
            } else if others.iter().any(|other| other.state != candidate.state) {
                shared.state = RowState::Mixed;
            }
            shared.keys = 0;
            shared.units.clear();
            rows.push(shared);
        }
    }
    let count = elements.len() as u32;
    let placed = elements.iter().find_map(|e| {
        in_run(scene, e.id()).map(|(parent, _)| format!("{} is placed by {parent}", e.id()))
    });
    let need =
        |minimum: u32| (count < minimum).then(|| format!("select at least {minimum} elements"));
    let strip = StripState {
        align: placed.clone().or_else(|| need(2)),
        distribute: placed.clone().or_else(|| need(3)),
        center: placed,
    };
    let mut tabs: Vec<PanelTab> = rows.iter().map(|r| r.tab).collect();
    tabs.sort();
    tabs.dedup();
    MultiView {
        ids: elements.iter().map(|e| e.id().to_string()).collect(),
        count,
        kinds,
        rows,
        tabs,
        strip,
    }
}

/// Whether two values are of the same type, so they can share a row.
fn same_kind(a: &RowValue, b: &RowValue) -> bool {
    std::mem::discriminant(a) == std::mem::discriminant(b)
        || matches!(a, RowValue::Off)
        || matches!(b, RowValue::Off)
}

/// What the panel shows for the selection.
pub fn panel_view(input: &PanelInput<'_>) -> PanelView {
    let ctx = Ctx { input };
    let elements: Vec<&Element> = input
        .selection
        .iter()
        .filter_map(|id| input.scene.element(id))
        .collect();
    let (single, multi) = match elements.as_slice() {
        [] => (None, None),
        [one] => (Some(single_view(&ctx, one)), None),
        many => (None, Some(multi_view(&ctx, many))),
    };
    PanelView {
        single,
        multi,
        read_only: input.playing,
        busy: input.busy,
    }
}

/// The box a child's relative sizes measure, for tests and the unit menu.
pub fn content_box(input: &PanelInput<'_>, id: &ElementId) -> (f64, f64) {
    parent_content_size(input.scene, input.resolved, input.resolution, id)
}
