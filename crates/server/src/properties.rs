//! What the properties panel shows (research R-03): a projection of the selection built from
//! the document and the evaluated scene, so the browser keeps no scene model.

mod dash_rows;
mod fill;
mod lifetime;
mod sources;
mod style_view;
use fill::{fill_row, gradient_row};

pub use lifetime::{fades, wipes};
pub use style_view::{style_summaries, style_view};

use crate::panel::{color_ref_text, parent_content_size, parent_of};
use crate::protocol::{
    ChildPlacement, ChildRow, CrossAxis, GroupDirection, GroupView, KindCount, LifetimeMixed,
    LifetimeView, MultiView, PanelTab, PanelView, PlacementMode, PositionMode, PositionView,
    PropertyRow, RowOffer, RowPart, RowSource, RowState, RowValue, SingleView, SizeModeView,
    StripState,
};
use fairyflow_core::eval::{Diagnostic, ResolvedKind};
use fairyflow_core::model::{ElementKind, Placement};
use fairyflow_core::timeline::value_at;
use fairyflow_core::track::{Property, Value};
use fairyflow_core::{
    Coord, Direction, Element, ElementId, PropKey, ResolvedScene, Scene, Settings, VarValue,
};
use lifetime::lifetime_view;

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
    /// The project's settings: its styles, and the constants, whose colors are shown by name and
    /// sampled between in transitions.
    pub settings: &'a Settings,
    /// The registered functions, to say where a bound function was defined.
    pub calls: &'a dyn fairyflow_core::Calls,
    /// The registered generators of programmable components (feature 023).
    pub generators: &'a dyn fairyflow_core::component::Generators,
    /// The components marked stale (feature 023).
    pub stale: &'a crate::stale::StaleMarks,
    /// The selected component's inputs at the playhead, for its parameter rows.
    pub component_inputs: Option<&'a fairyflow_core::component::Inputs>,
}

/// `value` to `places` decimals, never `-0`. Files store two.
fn round_to(value: f64, places: i32) -> f64 {
    let factor = 10f64.powi(places);
    let rounded = (value * factor).round() / factor;
    if rounded == 0.0 { 0.0 } else { rounded }
}

impl PanelInput<'_> {
    fn number(&self, element: &Element, property: Property) -> f64 {
        value_at(
            self.scene,
            element,
            property,
            self.playhead,
            &self.settings.constants,
        )
        .as_number()
        .unwrap_or_default()
    }

    fn color(&self, element: &Element, property: Property) -> Option<String> {
        match value_at(
            self.scene,
            element,
            property,
            self.playhead,
            &self.settings.constants,
        ) {
            Value::Color(color) => Some(color_ref_text(&color)),
            _ => None,
        }
    }

    /// The state of one or more tracks at the playhead, and their key count.
    fn state(&self, element: &Element, properties: &[Property]) -> (RowState, u32) {
        let (index, ms) = self.playhead;
        let segment = self.scene.segments().get(index).map(|s| *s.id());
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
        problem: None,
        binding: None,
        source: RowSource::Static,
        parts: Vec::new(),
        keyable: false,
        bound_value: None,
        any_bound: false,
        sources: Vec::new(),
        offer: None,
        bindable: false,
        automatic: false,
        step: 1.0,
        size_mode: None,
        styled: false,
        inherited_from: None,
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
            value: round_to(value, 2),
        },
    )
}

/// A width or height in pixels.
fn length_row(member: &str, length: Option<Coord>, px: f64, optional: bool) -> PropertyRow {
    let value = match length {
        None if optional => RowValue::Off,
        _ => RowValue::Length {
            px: round_to(px, 2),
        },
    };
    let mut result = row(member, member, "size", value);
    result.optional = optional;
    result.hint = match length {
        None => Some(format!("auto · {} px", round_to(px, 2))),
        Some(_) => None,
    };
    result
}

fn stroke_row(
    ctx: &PanelInput<'_>,
    element: &Element,
    present: bool,
    optional: bool,
) -> PropertyRow {
    let value = if present {
        RowValue::Stroke {
            color: ctx
                .color(element, Property::StrokeColor)
                .unwrap_or_else(|| "#000000".into()),
            width: round_to(ctx.number(element, Property::StrokeWidth), 2),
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

fn head_row(member: &str, label: &str, head: fairyflow_core::Head) -> PropertyRow {
    row(
        member,
        label,
        "appearance",
        RowValue::Head {
            style: head.style.name().to_string(),
            size: round_to(head.size.to_f64(), 2),
            options: fairyflow_core::HeadStyle::ALL
                .iter()
                .map(|style| style.name().to_string())
                .collect(),
        },
    )
}

/// The style rows of a text or code element: every value concrete (feature 015, FR-001).
fn style_rows(
    ctx: &PanelInput<'_>,
    element: &Element,
    style: &fairyflow_core::TextStyle,
) -> Vec<PropertyRow> {
    // A font that was not found is shown at the font field (feature 015, FR-016).
    let mut font = text_row("font", Some(&style.font), "");
    font.problem = ctx.resolved.diagnostics.iter().find_map(|d| match d {
        Diagnostic::MissingFont {
            element: Some(id),
            member: Some("font"),
            font: name,
        } if id == element.id() && *name == style.font => Some(d.to_string()),
        _ => None,
    });
    vec![
        font,
        size_row_of(style),
        number_row("weight", "weight", "appearance", f64::from(style.weight)),
        row(
            "italic",
            "italic",
            "appearance",
            RowValue::Bool {
                value: style.italic,
            },
        ),
        color_row(&style.color),
    ]
}

/// The font size of a text, code or math element.
fn size_row_of(style: &fairyflow_core::TextStyle) -> PropertyRow {
    number_row("size", "size", "appearance", style.size.to_f64())
}

/// The color a text, code or math element is drawn in.
fn color_row(color: &fairyflow_core::ColorRef) -> PropertyRow {
    row(
        "color",
        "color",
        "appearance",
        RowValue::Color {
            value: color_ref_text(color),
        },
    )
}

/// Why a formula does not typeset, shown under its source (feature 031). A formula can only be
/// like this when its file says so: edits that do not typeset are refused.
fn math_error_row(ctx: &PanelInput<'_>, element: &Element) -> Option<PropertyRow> {
    let problem = ctx.resolved.diagnostics.iter().find_map(|d| match d {
        Diagnostic::Math {
            element: id,
            message,
            line,
            column,
        } if id == element.id() => Some(format!("line {line}, column {column}: {message}")),
        _ => None,
    })?;
    let mut result = row(
        "error",
        "error",
        "appearance",
        RowValue::Text {
            value: problem.clone(),
        },
    );
    result.problem = Some(problem);
    result.editable = false;
    Some(result)
}

/// Whether `<text …>` spans in the text or code are read (feature 022).
fn rich_row(on: bool) -> PropertyRow {
    row("rich", "markup", "appearance", RowValue::Bool { value: on })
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
        ElementKind::Group(group) => group.direction().map(|d| (*parent.id(), d)),
        _ => None,
    }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-4
}

fn group_view(
    ctx: &PanelInput<'_>,
    element: &Element,
    group: &fairyflow_core::model::Group,
    px: (f64, f64),
) -> GroupView {
    let direction = match group.direction() {
        Some(Direction::Row) => GroupDirection::Row,
        Some(Direction::Column) => GroupDirection::Column,
        None => GroupDirection::None,
    };
    let (fx, fy) = (
        ctx.number(element, Property::AlignX),
        ctx.number(element, Property::AlignY),
    );
    let w_state = ctx.state(element, &[Property::W]);
    let h_state = ctx.state(element, &[Property::H]);
    let align = animated(
        row(
            "align",
            "align",
            "layout",
            RowValue::Pair {
                value: [round_to(fx, 4), round_to(fy, 4)],
            },
        ),
        ctx.state(element, &[Property::AlignX, Property::AlignY]),
    );
    let runs = group.direction().is_some();
    let sourced = |row: PropertyRow| {
        let mut row = bind_rows(ctx, element, vec![row]).remove(0);
        describe(&mut row, element.kind());
        row
    };
    GroupView {
        direction,
        w: sourced(animated(length_row("w", group.w(), px.0, true), w_state)),
        h: sourced(animated(length_row("h", group.h(), px.1, true), h_state)),
        padding: sourced(number_row(
            "padding",
            "padding",
            "layout",
            group.padding().to_f64(),
        )),
        align: sourced(align),
        gap: runs.then(|| sourced(number_row("gap", "gap", "layout", group.gap().to_f64()))),
        reserve: runs.then(|| {
            sourced(row(
                "reserve",
                "reserve",
                "layout",
                RowValue::Bool {
                    value: group.reserve(),
                },
            ))
        }),
        children: element
            .children()
            .iter()
            .map(|child| ChildRow {
                id: child.id().to_string(),
                name: child.name().map(str::to_string),
                kind: child.kind().shown_name().to_string(),
            })
            .collect(),
    }
}

fn child_placement(scene: &Scene, element: &Element) -> Option<ChildPlacement> {
    let Some(parent) = parent_of(scene, element.id()) else {
        // At the top level the parent is the slide, which always has a size. Arrows are placed
        // by their ends instead.
        if element.kind().is_pinned_path() {
            return None;
        }
        return Some(ChildPlacement {
            parent: "slide".into(),
            mode: PlacementMode::Explicit,
            cross_axis: None,
            cross: None,
            align_self: None,
            parent_sized: true,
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
        // A child whose size across is exactly `fill` is stretched (feature 022).
        let across = match direction {
            Direction::Column => PropKey::W,
            Direction::Row => PropKey::H,
        };
        let stretched = element.expr(across).is_some_and(|expr| expr.is_fill());
        let cross_axis = match fraction {
            _ if stretched => CrossAxis::Stretch,
            None => CrossAxis::Group,
            Some(f) if close(f, 0.0) => CrossAxis::Start,
            Some(f) if close(f, 0.5) => CrossAxis::Center,
            Some(f) if close(f, 1.0) => CrossAxis::End,
            Some(_) => CrossAxis::Custom,
        };
        return Some(ChildPlacement {
            parent: parent.id().to_string(),
            mode: PlacementMode::InRun,
            cross_axis: Some(cross_axis),
            cross: Some(
                match direction {
                    Direction::Column => "x",
                    Direction::Row => "y",
                }
                .into(),
            ),
            align_self: None,
            parent_sized: sized,
        });
    }
    let automatic = matches!(element.placement(), Placement::Auto { .. });
    Some(ChildPlacement {
        parent: parent.id().to_string(),
        mode: if automatic {
            PlacementMode::Automatic
        } else {
            PlacementMode::Explicit
        },
        cross_axis: None,
        cross: None,
        align_self: own.map(|(fx, fy)| [round_to(fx.to_f64(), 4), round_to(fy.to_f64(), 4)]),
        parent_sized: sized,
    })
}

/// The rows of one element and how its position is defined.
fn element_rows(ctx: &PanelInput<'_>, element: &Element) -> (Vec<PropertyRow>, PositionView) {
    let scene = ctx.scene;
    let resolved = ctx.resolved.get(element.id());
    let (slide_x, slide_y) = resolved.map(|r| r.slide_position()).unwrap_or_default();
    let px = resolved
        .map(|r| (r.local_bounds.w, r.local_bounds.h))
        .unwrap_or_default();
    let run = in_run(scene, element.id());
    let mut rows = Vec::new();

    // Position.
    let mode = match element.placement() {
        Placement::Auto { .. } if run.is_none() => PositionMode::Automatic,
        _ if run.is_some() => PositionMode::InRun,
        _ => PositionMode::Absolute,
    };
    for (member, value, property) in [("x", slide_x, Property::X), ("y", slide_y, Property::Y)] {
        let own = ctx.state(element, &[property]);
        let state = match mode {
            PositionMode::Automatic => (RowState::Automatic, 0),
            PositionMode::InRun => (RowState::Static, 0),
            PositionMode::Absolute => own,
        };
        let mut position = animated(number_row(member, member, "position", value), state);
        if let Some((parent, _)) = &run {
            position.editable = false;
            position.hint = Some(format!("placed by {parent}"));
        } else if mode == PositionMode::Automatic {
            position.hint = Some("automatic".into());
        }
        rows.push(position);
    }
    // Size and appearance, by kind.
    match element.kind() {
        ElementKind::Rect(rect) => {
            rows.push(length_row("w", Some(rect.w()), px.0, false));
            rows.push(length_row("h", Some(rect.h()), px.1, false));
            rows.push(fill_row(ctx, element, rect.fill().is_some(), true));
            rows.push(stroke_row(ctx, element, rect.stroke().is_some(), true));
            rows.extend(dash_rows::dash_rows(ctx, element));
            rows.push(number_row(
                "corner_radius",
                "radius",
                "appearance",
                rect.corner_radius().to_f64(),
            ));
        }
        ElementKind::Component(component) => {
            // Without its generator the box cannot change: the children would not follow.
            let available = ctx.generators.has(&component.generator);
            for (member, length, measured) in [("w", component.w, px.0), ("h", component.h, px.1)] {
                let mut row = length_row(member, Some(length), measured, false);
                if !available {
                    row.editable = false;
                    row.hint = Some(format!(
                        "generator '{}' is not registered",
                        component.generator
                    ));
                }
                rows.push(row);
            }
        }
        ElementKind::Ellipse(ellipse) => {
            rows.push(length_row("w", Some(ellipse.w()), px.0, false));
            rows.push(length_row("h", Some(ellipse.h()), px.1, false));
            rows.push(fill_row(ctx, element, ellipse.fill().is_some(), true));
            rows.push(stroke_row(ctx, element, ellipse.stroke().is_some(), true));
            rows.extend(dash_rows::dash_rows(ctx, element));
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
            for (member, own, other, length, size) in [
                ("w", PropKey::W, PropKey::H, image.w(), px.0),
                ("h", PropKey::H, PropKey::W, image.h(), px.1),
            ] {
                let mut size_row = length_row(member, length, size, false);
                if length.is_none() {
                    size_row.state = RowState::Automatic;
                    size_row.hint = Some("automatic".into());
                }
                // A fixed size next to a size that is bound: offer to let it follow (R-02).
                if length.is_some()
                    && element.expr(own).is_none()
                    && element.expr(other).is_some()
                    && !image.stretch()
                {
                    size_row.offer = Some(RowOffer {
                        label: "Make automatic".into(),
                        member: member.to_string(),
                    });
                }
                rows.push(size_row);
            }
            let mut stretch = row(
                "stretch",
                "stretch",
                "appearance",
                RowValue::Bool {
                    value: image.stretch(),
                },
            );
            stretch.section = "size".into();
            rows.push(stretch);
        }
        ElementKind::Text(text) => {
            rows.extend(style_rows(ctx, element, &text.style()));
            rows.push(rich_row(text.rich()));
        }
        ElementKind::Code(code) => {
            rows.extend(style_rows(ctx, element, &code.style()));
            rows.push(text_row("theme", Some(code.theme()), ""));
            // "language" does not fit the 52 px label column (feature 012 review).
            let mut language = text_row("language", Some(code.language()), "");
            language.label = "lang".to_string();
            rows.push(language);
            rows.push(rich_row(code.rich()));
        }
        ElementKind::Math(math) => {
            rows.push(color_row(&math.style.color));
            rows.push(size_row_of(&math.style));
            rows.extend(math_error_row(ctx, element));
        }
        ElementKind::Path(path) => {
            rows.push(fill_row(ctx, element, path.fill().is_some(), true));
            rows.push(stroke_row(ctx, element, path.stroke().is_some(), true));
            rows.extend(dash_rows::dash_rows(ctx, element));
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
                value: [round_to(end_point.0, 2), round_to(end_point.1, 2)],
            },
        );
        end_row = animated(end_row, end_state);
        rows.push(end_row);
    }

    // Transform.
    let sx = ctx.number(element, Property::ScaleX);
    let sy = ctx.number(element, Property::ScaleY);
    let scale_value = if close(sx, sy) {
        RowValue::Number {
            value: round_to(sx, 4),
        }
    } else {
        RowValue::Pair {
            value: [round_to(sx, 4), round_to(sy, 4)],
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
    let opacity_row = animated(
        row(
            "opacity",
            "opacity",
            "transform",
            RowValue::Number {
                value: round_to(opacity, 4),
            },
        ),
        ctx.state(element, &[Property::Opacity]),
    );
    rows.push(opacity_row);
    let side = |property| round_to(ctx.number(element, property), 4);
    let mut clip_row = animated(
        row(
            "clip",
            "clip",
            "transform",
            RowValue::Insets {
                left: side(Property::ClipLeft),
                top: side(Property::ClipTop),
                right: side(Property::ClipRight),
                bottom: side(Property::ClipBottom),
            },
        ),
        ctx.state(
            element,
            &[
                Property::ClipLeft,
                Property::ClipTop,
                Property::ClipRight,
                Property::ClipBottom,
            ],
        ),
    );
    clip_row.step = 0.01;
    rows.push(clip_row);
    // The pivot as a point on the slide: the fractions of the element's box.
    let (fx, fy) = element.transform().pivot();
    let pivot = resolved.map(|r| {
        let b = r.local_bounds;
        let (px, py) = r
            .transform
            .apply(b.x + fx.to_f64() * b.w, b.y + fy.to_f64() * b.h);
        [round_to(px, 2), round_to(py, 2)]
    });
    let pivot_row = row(
        "pivot",
        "pivot",
        "transform",
        pivot.map_or(RowValue::Off, |value| RowValue::Pair { value }),
    );

    // The origin: the fractions of the box that x and y place, or none when they place the
    // element's own coordinate origin (feature 017).
    let origin_row = row(
        "origin",
        "origin",
        "position",
        match element.transform().origin() {
            Some(fairyflow_core::Origin::Fraction(fx, fy)) => RowValue::Pair {
                value: [round_to(fx.to_f64(), 2), round_to(fy.to_f64(), 2)],
            },
            None => RowValue::Pair { value: [0.0, 0.0] },
            Some(fairyflow_core::Origin::Start) => RowValue::Off,
        },
    );
    rows.push(origin_row);
    rows.push(pivot_row);

    if ctx.playing {
        for row in &mut rows {
            row.editable = false;
        }
    }
    (rows, PositionView { mode })
}

/// The tab a row goes in (research R-11): position, size and transform in Position; fill, stroke,
/// corners, heads, gaps and text styling in Style; a code element's language and a formula's
/// error in Text; an image's file in Image.
fn tab_of(member: &str, kind: &ElementKind) -> PanelTab {
    match (member, kind) {
        ("language" | "rich" | "error", _) => PanelTab::Text,
        ("path" | "stretch", ElementKind::Image(_)) => PanelTab::Image,
        (
            "style" | "fill" | "stroke" | "dash" | "dash_offset" | "line_cap" | "corner_radius"
            | "closed" | "start_head" | "end_head" | "start_gap" | "end_gap" | "font" | "color"
            | "theme" | "weight" | "italic",
            _,
        ) => PanelTab::Style,
        ("size", ElementKind::Text(_) | ElementKind::Code(_) | ElementKind::Math(_)) => {
            PanelTab::Style
        }
        _ => PanelTab::Position,
    }
}

/// The tabs an element of this kind shows, in order (FR-011).
fn tabs_of(kind: &ElementKind) -> Vec<PanelTab> {
    match kind {
        ElementKind::Text(_) | ElementKind::Code(_) | ElementKind::Math(_) => vec![
            PanelTab::Text,
            PanelTab::Position,
            PanelTab::Style,
            PanelTab::Lifetime,
        ],
        ElementKind::Rect(_) | ElementKind::Ellipse(_) | ElementKind::Path(_) => {
            vec![PanelTab::Position, PanelTab::Style, PanelTab::Lifetime]
        }
        ElementKind::Image(_) => vec![PanelTab::Position, PanelTab::Image, PanelTab::Lifetime],
        ElementKind::Group(_) => vec![
            PanelTab::Position,
            PanelTab::Layout,
            PanelTab::Variables,
            PanelTab::Lifetime,
        ],
        ElementKind::Component(_) => {
            vec![PanelTab::Parameters, PanelTab::Position, PanelTab::Lifetime]
        }
    }
}

fn with_tabs(mut rows: Vec<PropertyRow>, kind: &ElementKind) -> Vec<PropertyRow> {
    for row in &mut rows {
        row.tab = tab_of(&row.member, kind);
        describe(row, kind);
    }
    rows
}

/// What the member table says about a row: whether an expression can drive it, whether it may be
/// automatic on this kind, how far a step moves it, and how the size is decided.
fn describe(row: &mut PropertyRow, kind: &ElementKind) {
    // Rows that hold a pair are named for the pair; the table names the first member.
    let name = match row.member.as_str() {
        "scale" => "scale_x",
        "align" => "align_x",
        "clip" => "clip_left",
        other => other,
    };
    let spec = fairyflow_core::member::by_name(name);
    row.step = match (spec, row.member.as_str()) {
        (Some(spec), _) => spec.step,
        (None, "weight") => 100.0,
        _ => 1.0,
    };
    // Parts are bound through their own rows, and the panel leaves the pivot to the console.
    row.bindable = spec.is_some_and(|s| s.bindable)
        && row.parts.is_empty()
        && row.member != "pivot"
        && matches!(
            row.value,
            RowValue::Number { .. }
                | RowValue::Length { .. }
                | RowValue::Color { .. }
                | RowValue::Pair { .. }
                | RowValue::Mixed
        );
    row.automatic = spec.is_some_and(|s| s.automatic.contains(kind)) && row.parts.is_empty();
    if matches!(row.member.as_str(), "w" | "h") {
        row.size_mode = kind.size_mode().map(|mode| match mode {
            fairyflow_core::SizeMode::Fixed => SizeModeView::Fixed,
            fairyflow_core::SizeMode::Optional => SizeModeView::Optional,
            fairyflow_core::SizeMode::FromContent => SizeModeView::FromContent,
        });
    }
}

/// The expression key a row's member is bound through, if the element binds it. `x` and `y` show
/// the pair's expression when `pos` is bound, `scale` shows either axis's.
fn bound_key(element: &Element, member: &str) -> Option<PropKey> {
    let key_of = |name: &str| fairyflow_core::member::by_name(name).and_then(|m| m.key);
    let candidates: Vec<PropKey> = match member {
        // `x` and `y` also show the pair's expression when `pos` is bound.
        "x" | "y" => key_of(member).into_iter().chain([PropKey::Pos]).collect(),
        "scale" => vec![PropKey::ScaleX, PropKey::ScaleY],
        // Each side is bound through its own part.
        "clip" => Vec::new(),
        _ => key_of(member).into_iter().collect(),
    };
    candidates
        .into_iter()
        .find(|key| element.expr(*key).is_some())
}

/// Why an expression fails at the playhead, if it does.
fn expression_problem(ctx: &PanelInput<'_>, element: &Element, key: PropKey) -> Option<String> {
    ctx.resolved.diagnostics.iter().find_map(|d| match d {
        Diagnostic::Expression {
            element: Some(id),
            property,
            problem,
        } if id == element.id() && property == key.name() => Some(problem.to_string()),
        _ => None,
    })
}

/// A note for a binding whose function exists only in the console (feature 021, FR-007).
fn console_function_note(ctx: &PanelInput<'_>, expr: &fairyflow_core::Expr) -> Option<String> {
    let mut names: Vec<String> = Vec::new();
    expr.ast().walk(&mut |node| {
        if let fairyflow_core::expr::Node::Call(callee, _) = &node.node
            && let Some(name) = fairyflow_core::expr::interp::is_external_call(callee)
            && ctx.calls.origin(name).as_deref() == Some("console")
            && !names.iter().any(|n| n == name)
        {
            names.push(name.to_string());
        }
    });
    let first = names.first()?;
    Some(format!(
        "`{first}` is defined only in the console and is lost when the editor restarts"
    ))
}

/// Where a value comes from, given its track state and its binding.
fn source_of(state: RowState, binding: Option<&crate::protocol::BindingView>) -> RowSource {
    match (binding, state) {
        (Some(binding), _) if binding.error.is_some() => RowSource::BoundError,
        (Some(_), _) => RowSource::Bound,
        (None, RowState::OnKey) => RowSource::OnKey,
        (None, RowState::Interpolated) => RowSource::Interpolated,
        _ => RowSource::Static,
    }
}

/// The values of a combined row: member, label, tracks and the expression key, if any.
type PartSpec = (&'static str, &'static str, Vec<Property>, Option<PropKey>);

/// A part of a combined row, with the tracks and expression key of the member `name`.
fn part_of(part: &'static str, label: &'static str, name: &str) -> PartSpec {
    let member = fairyflow_core::member::by_name(name).expect("a part names a member");
    (
        part,
        label,
        member.property.into_iter().collect(),
        member.key,
    )
}

fn part_specs(member: &str) -> Vec<PartSpec> {
    match member {
        "stroke" => vec![
            part_of("stroke_color", "Colour", "stroke_color"),
            part_of("stroke_width", "Width", "stroke_width"),
        ],
        "start_head" => vec![
            ("start_head", "Style", vec![], None),
            ("start_head_size", "Size", vec![], None),
        ],
        "end_head" => vec![
            ("end_head", "Style", vec![], None),
            ("end_head_size", "Size", vec![], None),
        ],
        "scale" => vec![
            part_of("scale", "x", "scale_x"),
            part_of("scale", "y", "scale_y"),
        ],
        "clip" => vec![
            part_of("clip_left", "L", "clip_left"),
            part_of("clip_top", "T", "clip_top"),
            part_of("clip_right", "R", "clip_right"),
            part_of("clip_bottom", "B", "clip_bottom"),
        ],
        "align" => vec![
            part_of("align", "x", "align_x"),
            part_of("align", "y", "align_y"),
        ],
        "end" => vec![part_of("end", "x", "end_x"), part_of("end", "y", "end_y")],
        _ => vec![],
    }
}

fn parts_of(ctx: &PanelInput<'_>, element: &Element, member: &str) -> Vec<RowPart> {
    // An expression on the row's own member, such as an attached `end`, drives every part.
    let whole = fairyflow_core::member::by_name(member).and_then(|m| m.key);
    part_specs(member)
        .iter()
        .map(|(part, label, properties, key)| {
            let (state, _) = ctx.state(element, properties);
            let bound = key.iter().copied().chain(whole);
            let source = match bound.into_iter().find(|k| element.expr(*k).is_some()) {
                Some(key) if expression_problem(ctx, element, key).is_some() => {
                    RowSource::BoundError
                }
                Some(_) => RowSource::Bound,
                None => source_of(state, None),
            };
            RowPart {
                member: (*part).to_string(),
                label: (*label).to_string(),
                source,
                keyable: crate::panel::keyable_member(part),
                bindable: false,
                styled: false,
                inherited_from: None,
            }
        })
        .collect()
}

/// The one element an expression reads, if it reads exactly one.
fn single_source(ctx: &PanelInput<'_>, element: &Element, key: PropKey) -> Option<String> {
    let mut ids: Vec<ElementId> = fairyflow_core::expr::scope::references(ctx.scene, element.id())
        .into_iter()
        .filter(|(k, _)| *k == key)
        .map(|(_, id)| id)
        .collect();
    ids.sort();
    ids.dedup();
    match ids.as_slice() {
        [one] => Some(one.to_string()),
        _ => None,
    }
}

/// Marks the rows whose property an expression drives, with the failure at the playhead if
/// there is one, and gives every row its source (feature 019).
fn bind_rows(
    ctx: &PanelInput<'_>,
    element: &Element,
    mut rows: Vec<PropertyRow>,
) -> Vec<PropertyRow> {
    for row in &mut rows {
        row.keyable = crate::panel::keyable_row(&row.member);
        if let Some(key) = bound_key(element, &row.member)
            && let Some(expr) = element.expr(key)
        {
            let error = expression_problem(ctx, element, key);
            row.binding = Some(crate::protocol::BindingView {
                key: key.name().to_string(),
                text: expr.text().to_string(),
                location: error.as_deref().and_then(crate::code_reload::location_in),
                error,
                source: single_source(ctx, element, key),
                note: console_function_note(ctx, expr),
            });
            row.editable = true;
        }
        row.parts = parts_of(ctx, element, &row.member);
        row.source = match row.parts.split_first() {
            Some((first, rest)) => {
                if rest.iter().all(|p| p.source == first.source) {
                    first.source
                } else {
                    RowSource::Mixed
                }
            }
            None => source_of(row.state, row.binding.as_ref()),
        };
        row.sources = vec![row.source];
        row.any_bound = row.binding.is_some();
    }
    rows
}

/// The value as a bound field shows it.
pub(crate) fn display_value(value: &RowValue) -> Option<String> {
    use crate::panel::number;
    match value {
        RowValue::Number { value } => Some(number(*value)),
        RowValue::Length { px, .. } => Some(number(*px)),
        RowValue::Color { value } => Some(value.clone()),
        RowValue::Pair { value } => Some(format!("({}, {})", number(value[0]), number(value[1]))),
        _ => None,
    }
}

fn single_view(ctx: &PanelInput<'_>, element: &Element) -> SingleView {
    let scene = ctx.scene;
    let (rows, position) = element_rows(ctx, element);
    let rows = sourced_rows(ctx, element, rows);
    let source = element.kind().source().map(str::to_string);
    let resolved = ctx.resolved.get(element.id());
    let px = resolved
        .map(|r| (r.local_bounds.w, r.local_bounds.h))
        .unwrap_or_default();
    let group = match element.kind() {
        ElementKind::Group(group) => {
            let mut view = group_view(ctx, element, group, px);
            if ctx.playing {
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
        kind: element.kind().shown_name().to_string(),
        alive: resolved.is_none_or(|r| r.alive),
        tabs: tabs_of(element.kind()),
        source,
        rows,
        position,
        lifetime: lifetime_view(ctx, element),
        group,
        child: child_placement(scene, element),
        variables: variable_views(ctx, Some(element.id()), element.vars()),
        component: component_view(ctx, element),
    }
}

/// An element's rows as the panel shows them: in their tabs, each with where its value comes
/// from, and the Style picker first.
fn sourced_rows(
    ctx: &PanelInput<'_>,
    element: &Element,
    rows: Vec<PropertyRow>,
) -> Vec<PropertyRow> {
    let mut rows = bind_rows(ctx, element, with_tabs(rows, element.kind()));
    sources::mark_sources(ctx, element, &mut rows);
    if let Some(picker) = sources::picker_row(ctx, element) {
        rows.insert(0, picker);
    }
    rows
}

/// The generator of a component, whether it is there, and its stale mark.
fn component_view(
    ctx: &PanelInput<'_>,
    element: &Element,
) -> Option<crate::protocol::ComponentView> {
    use crate::stale::StaleReason;
    let ElementKind::Component(component) = element.kind() else {
        return None;
    };
    let available = ctx.generators.has(&component.generator);
    let label = element.label().to_string();
    let note = (!available).then(|| {
        format!(
            "generator '{}' is not registered; the parameters and size of {label} are locked",
            component.generator
        )
    });
    let key = (ctx.scene.id().clone(), *element.id());
    let stale = ctx.stale.get(&key).map(|reason| {
        let (code, text, error) = match reason {
            StaleReason::CodeChanged => (
                "code_changed",
                "The generator's current code makes other children than the stored ones."
                    .to_string(),
                None,
            ),
            StaleReason::Impure => (
                "impure",
                "The generator does not appear to be pure: two runs with the same inputs gave different children.".to_string(),
                None,
            ),
            StaleReason::Failed(error) => (
                "failed",
                "The generator failed; the stored children stay in use.".to_string(),
                Some(error.clone()),
            ),
        };
        let location = error.as_deref().and_then(crate::code_reload::location_in);
        crate::protocol::StaleView {
            reason: code.to_string(),
            text,
            error,
            location,
        }
    });
    let signature = if available {
        ctx.generators.signature(&component.generator)
    } else {
        None
    };
    let params = component
        .params
        .iter()
        .map(|param| {
            use fairyflow_core::model::{ParamType, ParamValue};
            let ty = match param.ty {
                ParamType::List(item) => format!("list:{}", item.name()),
                other => other
                    .scalar()
                    .map(|t| t.name().to_string())
                    .unwrap_or_default(),
            };
            let (kind, text, keys) = match &param.value {
                ParamValue::List(_) | ParamValue::Scalar(VarValue::Const(_)) => ("const", None, 0),
                ParamValue::Scalar(VarValue::Keys(keys)) => ("keys", None, keys.len() as u32),
                ParamValue::Scalar(VarValue::Expr(expr)) => {
                    ("expr", Some(expr.text().to_string()), 0)
                }
            };
            let now = ctx
                .component_inputs
                .and_then(|inputs| inputs.params.iter().find(|(n, _)| n == &param.name))
                .map(|(_, arg)| arg.clone());
            let value = match (now, &param.value) {
                (Some(fairyflow_core::component::ParamArg::Scalar(v)), _) => {
                    serde_json::to_string(&v)
                }
                (Some(fairyflow_core::component::ParamArg::List(v)), _) => {
                    serde_json::to_string(&v)
                }
                (None, ParamValue::List(v)) => serde_json::to_string(v),
                (None, ParamValue::Scalar(VarValue::Const(v))) => serde_json::to_string(v),
                (None, ParamValue::Scalar(VarValue::Keys(k))) => {
                    serde_json::to_string(&k.first().map(|k| k.v.clone()))
                }
                (None, ParamValue::Scalar(VarValue::Expr(e))) => {
                    serde_json::to_string(e.fallback())
                }
            }
            .unwrap_or_default();
            let range = signature
                .as_ref()
                .and_then(|s| s.iter().find(|p| p.name == param.name))
                .and_then(|p| p.range);
            let source = match &param.value {
                ParamValue::List(_) | ParamValue::Scalar(VarValue::Const(_)) => RowSource::Static,
                ParamValue::Scalar(VarValue::Expr(_)) => RowSource::Bound,
                ParamValue::Scalar(VarValue::Keys(track)) => key_source(ctx, track),
            };
            crate::protocol::ParamView {
                name: param.name.clone(),
                ty,
                kind: kind.to_string(),
                value,
                text,
                keys,
                min: range.map(|r| r.0),
                max: range.map(|r| r.1),
                editable: available && !ctx.playing,
                source,
            }
        })
        .collect();
    let code = ctx
        .generators
        .source(&component.generator)
        .map(|(file, line)| crate::protocol::CodeLocation { file, line });
    let code_unavailable = match (&code, available) {
        (Some(_), _) => None,
        // The same reason the parameters are locked.
        (None, false) => note.clone(),
        (None, true) => Some(format!(
            "generator '{}' is not defined in one of the project's files",
            component.generator
        )),
    };
    Some(crate::protocol::ComponentView {
        code,
        code_unavailable,
        generator: component.generator.clone(),
        available,
        note,
        stale,
        console_name: label,
        params,
    })
}

/// Whether the playhead is on one of a variable's or parameter's keys, or between them.
fn key_source(ctx: &PanelInput<'_>, track: &[fairyflow_core::track::Key]) -> RowSource {
    let (index, ms) = ctx.playhead;
    let segment = ctx.scene.segments().get(index).map(|s| *s.id());
    let on_key = track
        .iter()
        .any(|k| Some(&k.seg) == segment.as_ref() && (f64::from(k.at) - ms).abs() < 0.5);
    if on_key {
        RowSource::OnKey
    } else {
        RowSource::Interpolated
    }
}

/// The variables of a group (or of the slide), with their values at the playhead.
fn variable_views(
    ctx: &PanelInput<'_>,
    owner: Option<&ElementId>,
    vars: &std::collections::BTreeMap<String, fairyflow_core::Variable>,
) -> Vec<crate::protocol::VariableView> {
    vars.iter()
        .map(|(name, var)| {
            let value = ctx
                .resolved
                .variables
                .iter()
                .find(|(o, n, _)| o.as_ref() == owner && n == name)
                .map(|(_, _, v)| crate::session::key_value_label(v))
                .unwrap_or_default();
            let (kind, text, keys) = match &var.value {
                VarValue::Const(_) => ("const", None, 0),
                VarValue::Keys(keys) => ("keys", None, keys.len() as u32),
                VarValue::Expr(expr) => ("expr", Some(expr.text().to_string()), 0),
            };
            let error = ctx.resolved.diagnostics.iter().find_map(|d| match d {
                Diagnostic::Expression {
                    element,
                    property,
                    problem,
                } if element.as_ref() == owner
                    && property.strip_prefix("vars.") == Some(name.as_str()) =>
                {
                    Some(problem.to_string())
                }
                _ => None,
            });
            let source = match &var.value {
                VarValue::Const(_) => RowSource::Static,
                VarValue::Expr(_) if error.is_some() => RowSource::BoundError,
                VarValue::Expr(_) => RowSource::Bound,
                VarValue::Keys(track) => key_source(ctx, track),
            };
            crate::protocol::VariableView {
                source,
                name: name.clone(),
                ty: var.ty.name().to_string(),
                kind: kind.to_string(),
                text,
                value,
                keys,
                error,
            }
        })
        .collect()
}

fn multi_view(ctx: &PanelInput<'_>, elements: &[&Element]) -> MultiView {
    let scene = ctx.scene;
    let mut kinds: Vec<KindCount> = Vec::new();
    for element in elements {
        let kind = element.kind().shown_name();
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
        .map(|e| sourced_rows(ctx, e, element_rows(ctx, e).0))
        .collect();
    let mut rows = Vec::new();
    if let Some((first, rest)) = all_rows.split_first() {
        for candidate in first {
            if matches!(
                candidate.member.as_str(),
                "x" | "y" | "end" | "pivot" | "error"
            ) {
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
            if let Some(value) =
                crate::dash::shared_value(&candidate.value, others.iter().map(|o| &o.value))
            {
                // One pattern, even where it is another preset at another width.
                shared.value = value;
                if others.iter().any(|other| other.state != candidate.state) {
                    shared.state = RowState::Mixed;
                }
            } else if candidate.member == "style" {
                // The picker stays a picker, showing no style when they differ.
                if let RowValue::Choice { value, .. } = &mut shared.value
                    && others.iter().any(|other| other.value != candidate.value)
                {
                    value.clear();
                    shared.state = RowState::Mixed;
                }
            } else if others.iter().any(|other| other.value != candidate.value) {
                shared.value = RowValue::Mixed;
                shared.state = RowState::Mixed;
            } else if others.iter().any(|other| other.state != candidate.state) {
                shared.state = RowState::Mixed;
            }
            shared.keys = 0;
            merge_sources(&mut shared, candidate, &others);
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
    tabs.push(PanelTab::Lifetime);
    tabs.sort();
    tabs.dedup();
    let lifetimes: Vec<LifetimeView> = elements.iter().map(|e| lifetime_view(ctx, e)).collect();
    let lifetime_mixed = lifetime_mixed(&lifetimes);
    let lifetime = lifetimes
        .into_iter()
        .next()
        .expect("a multi-selection has elements");
    MultiView {
        ids: elements.iter().map(|e| e.id().to_string()).collect(),
        count,
        kinds,
        rows,
        tabs,
        strip,
        lifetime,
        lifetime_mixed,
    }
}

/// Which parts of these lifetimes are not all the same.
fn lifetime_mixed(views: &[LifetimeView]) -> LifetimeMixed {
    fn differs<T: PartialEq>(views: &[LifetimeView], part: impl Fn(&LifetimeView) -> &T) -> bool {
        views
            .split_first()
            .is_some_and(|(first, rest)| rest.iter().any(|view| part(view) != part(first)))
    }
    LifetimeMixed {
        born: differs(views, |v| &v.born),
        dies: differs(views, |v| &v.dies),
        fade_in: differs(views, |v| &v.fade_in),
        fade_out: differs(views, |v| &v.fade_out),
        wipe_in: differs(views, |v| &v.wipe_in),
        wipe_out: differs(views, |v| &v.wipe_out),
    }
}

/// Gives a shared row the sources of its targets: equal sources stay, otherwise `mixed`.
fn merge_sources(shared: &mut PropertyRow, first: &PropertyRow, others: &[&PropertyRow]) {
    let all: Vec<&PropertyRow> = std::iter::once(first)
        .chain(others.iter().copied())
        .collect();
    (shared.source, shared.inherited_from) =
        sources::combined(all.iter().map(|r| (r.source, r.inherited_from.clone())));
    shared.styled = all.iter().any(|r| r.styled);
    shared.parts = first.parts.clone();
    for (i, part) in shared.parts.iter_mut().enumerate() {
        let theirs = all.iter().filter_map(|r| r.parts.get(i));
        (part.source, part.inherited_from) =
            sources::combined(theirs.map(|p| (p.source, p.inherited_from.clone())));
    }
    let mut sources: Vec<RowSource> = all.iter().map(|r| r.source).collect();
    sources.sort();
    sources.dedup();
    shared.sources = sources;
    shared.any_bound = all.iter().any(|r| r.any_bound);
    shared.binding = None;
    shared.bound_value = None;
    if shared.any_bound {
        // Equal values show; different ones are "mixed".
        let shown: Vec<Option<String>> = all.iter().map(|r| display_value(&r.value)).collect();
        if let Some(Some(first_value)) = shown.first()
            && shown.iter().all(|v| v.as_ref() == Some(first_value))
        {
            shared.bound_value = Some(first_value.clone());
        }
        if all
            .iter()
            .all(|r| r.binding.as_ref().map(|b| &b.key) == first.binding.as_ref().map(|b| &b.key))
            && let Some(binding) = &first.binding
        {
            shared.binding = Some(crate::protocol::BindingView {
                key: binding.key.clone(),
                text: String::new(),
                error: None,
                location: None,
                source: None,
                note: None,
            });
        }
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
    let elements: Vec<&Element> = input
        .selection
        .iter()
        .filter_map(|id| input.scene.element(id))
        .collect();
    let (single, multi) = match elements.as_slice() {
        [] => (None, None),
        [one] => (Some(single_view(input, one)), None),
        many => (None, Some(multi_view(input, many))),
    };
    let locked_by = input
        .selection
        .iter()
        .find_map(|id| fairyflow_core::op::component_above(input.scene, id, false));
    PanelView {
        single,
        multi,
        read_only: input.playing || locked_by.is_some(),
        locked_by,
        busy: input.busy,
        slide_variables: variable_views(input, None, input.scene.vars()),
        layout_actions: crate::layout_actions::states(input.scene, input.selection),
        style: sources::selection_style(&elements),
    }
}

/// The box a child's relative sizes measure, for tests and the unit menu.
pub fn content_box(input: &PanelInput<'_>, id: &ElementId) -> (f64, f64) {
    parent_content_size(input.scene, input.resolved, input.resolution, id)
}
