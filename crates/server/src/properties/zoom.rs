//! The panel's view of the camera (feature 036): a group's Zoom section and the selected
//! slide's Camera tab.

use super::*;

/// A group's zoom, focus and clip switch (feature 036): the folded Zoom section of its Layout
/// tab. The values are what plays at the playhead.
pub(super) fn zoom_rows(
    ctx: &PanelInput<'_>,
    element: &Element,
    group: &fairyflow_core::model::Group,
) -> Vec<PropertyRow> {
    let (zoom, focus) = zoom_now(ctx, element);
    let zoom_row = animated(
        row(
            "zoom",
            "zoom",
            "zoom",
            RowValue::Number {
                value: round_to(zoom, 4),
            },
        ),
        ctx.state(element, &[Property::Zoom]),
    );
    let mut focus_row = animated(
        row(
            "focus",
            "focus",
            "zoom",
            RowValue::Pair {
                value: [round_to(focus.0, 2), round_to(focus.1, 2)],
            },
        ),
        ctx.state(element, &[Property::Focus]),
    );
    // An unset focus follows the box centre; clearing the field goes back to it.
    focus_row.optional = true;
    let clip_row = row(
        "zoom_clip",
        "Clip to box",
        "zoom",
        RowValue::Bool {
            value: group.zoom_clip(),
        },
    );
    vec![zoom_row, focus_row, clip_row]
}

/// A group's zoom and focus at the playhead, as played (the box centre when unset).
pub(super) fn zoom_now(ctx: &PanelInput<'_>, element: &Element) -> (f64, (f64, f64)) {
    match ctx.resolved.get(element.id()) {
        Some(resolved) => match resolved.played_camera {
            Some(camera) => (camera.zoom, camera.focus),
            None => (1.0, resolved.local_bounds.center()),
        },
        None => (1.0, (0.0, 0.0)),
    }
}

/// A zoom factor as the summary shows it: one decimal, without a trailing `.0`.
fn zoom_text(zoom: f64) -> String {
    let rounded = (zoom * 10.0).round() / 10.0;
    if rounded.fract() == 0.0 {
        format!("{rounded:.0}")
    } else {
        format!("{rounded:.1}")
    }
}

/// The header line of a group's Zoom section (research R-12).
pub(super) fn zoom_summary(ctx: &PanelInput<'_>, element: &Element) -> Option<ZoomSummary> {
    let ElementKind::Group(group) = element.kind() else {
        return None;
    };
    let (zoom, _) = zoom_now(ctx, element);
    let keyed = element.track(Property::Zoom).is_some() || element.track(Property::Focus).is_some();
    let bound = element.expr(PropKey::Zoom).is_some() || element.expr(PropKey::Focus).is_some();
    let how = match (bound, keyed) {
        (true, _) => " (bound)",
        (false, true) => " (keyed)",
        _ => "",
    };
    Some(ZoomSummary {
        text: format!("Zoom · {}×{how}", zoom_text(zoom)),
        open_by_default: group.is_zoom_group(element) || !group.zoom_clip(),
    })
}

/// The selected slide: a Camera tab with `zoom` and `focus`, and its variables (feature 036).
pub(super) fn slide_view(ctx: &PanelInput<'_>) -> crate::protocol::SlideView {
    let camera = ctx.scene.camera();
    let (zoom, focus) = match ctx.resolved.played_slide_camera {
        Some(c) => (c.zoom, c.focus),
        None => (
            1.0,
            (
                ctx.resolved.slide_size.0 / 2.0,
                ctx.resolved.slide_size.1 / 2.0,
            ),
        ),
    };
    let (index, ms) = ctx.playhead;
    let segment = ctx.scene.segments().get(index).map(|s| *s.id());
    let state_of = |property: Property| -> (RowState, u32) {
        let Some(track) = camera.tracks.get(&property) else {
            return (RowState::Static, 0);
        };
        let keys = track.len() as u32;
        let on_key = track
            .iter()
            .any(|key| Some(&key.seg) == segment.as_ref() && (f64::from(key.at) - ms).abs() < 0.5);
        let state = if keys == 0 {
            RowState::Static
        } else if on_key {
            RowState::OnKey
        } else {
            RowState::Interpolated
        };
        (state, keys)
    };
    let mut zoom_row = animated(
        row(
            "zoom",
            "zoom",
            "camera",
            RowValue::Number {
                value: round_to(zoom, 4),
            },
        ),
        state_of(Property::Zoom),
    );
    let mut focus_row = animated(
        row(
            "focus",
            "focus",
            "camera",
            RowValue::Pair {
                value: [round_to(focus.0, 2), round_to(focus.1, 2)],
            },
        ),
        state_of(Property::Focus),
    );
    // An unset focus is the slide centre; clearing the field goes back to it.
    focus_row.optional = true;
    for (row, key) in [
        (&mut zoom_row, PropKey::Zoom),
        (&mut focus_row, PropKey::Focus),
    ] {
        row.tab = PanelTab::Camera;
        row.keyable = true;
        row.editable = !ctx.playing;
        if let Some(expr) = camera.exprs.get(&key) {
            row.binding = Some(crate::protocol::BindingView {
                key: key.name().to_string(),
                text: expr.text().to_string(),
                error: None,
                location: None,
                source: None,
                note: None,
            });
            row.any_bound = true;
        }
        row.source = source_of(row.state, row.binding.as_ref());
        row.sources = vec![row.source];
    }
    crate::protocol::SlideView {
        name: ctx.scene.name().to_string(),
        tabs: vec![PanelTab::Camera, PanelTab::Variables],
        rows: vec![zoom_row, focus_row],
        variables: variable_views(ctx, None, ctx.scene.vars()),
    }
}
