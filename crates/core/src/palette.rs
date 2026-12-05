//! Styles and constants removed while in use (feature 015, R-10; feature 028, R-11, R-12):
//! nothing changes how it looks. Uses by elements and scenes are ops that go in the same
//! transaction as the settings change; uses by styles are rewritten in the new settings before
//! they are committed.

use crate::color::{Color, ColorRef};
use crate::coord::Coord;
use crate::model::{ConstValue, Element, ElementKind, Scene, Settings};
use crate::op::Op;
use crate::style::{DashRef, Fill, NumberRef, Style, StyleProps, chain, is_builtin, with_values};
use crate::track::Value;
use std::collections::HashMap;

/// Replaces `name` with `value` in a color.
fn swap(color: &mut ColorRef, name: &str, value: Color) -> bool {
    if color.name() == Some(name) {
        *color = ColorRef::Literal(value);
        true
    } else {
        false
    }
}

/// Replaces `name` in the colors a set of properties holds.
fn swap_props(props: &mut StyleProps, name: &str, value: Color) -> usize {
    let fill = props.fill.iter_mut().flat_map(Fill::colors_mut);
    fill.chain(props.stroke_color.as_mut())
        .chain(props.color.as_mut())
        .map(|color| usize::from(swap(color, name, value)))
        .sum()
}

/// Rewrites `color='name'` (either quote) in markup to the literal value.
fn swap_markup(markup: &mut String, name: &str, value: Color) -> bool {
    let mut changed = false;
    for quote in ['\'', '"'] {
        let from = format!("color={quote}{name}{quote}");
        if markup.contains(&from) {
            *markup = markup.replace(&from, &format!("color={quote}{value}{quote}"));
            changed = true;
        }
    }
    changed
}

/// The kind with the markup spans naming `name` replaced, or `None` if it has none.
fn kind_without(kind: &ElementKind, name: &str, value: Color) -> Option<ElementKind> {
    let mut kind = kind.clone();
    let changed = match &mut kind {
        ElementKind::Text(t) => swap_markup(&mut t.markup, name, value),
        ElementKind::Code(c) => swap_markup(&mut c.source, name, value),
        _ => false,
    };
    changed.then_some(kind)
}

/// The ops that replace each use of the `removed` colors in `scenes` with its last value, and how
/// many uses each color had, in the order given.
pub fn replace_removed_colors(
    scenes: &[Scene],
    removed: &[(String, Color)],
) -> (Vec<Op>, Vec<usize>) {
    let mut ops = Vec::new();
    let mut counts = vec![0usize; removed.len()];
    for scene in scenes {
        let mut background = scene.background.clone();
        for (index, (name, value)) in removed.iter().enumerate() {
            if background.as_mut().is_some_and(|c| swap(c, name, *value)) {
                counts[index] += 1;
            }
        }
        if background != scene.background {
            ops.push(Op::SetSceneBackground {
                id: scene.id.clone(),
                background,
            });
        }
        scene.walk(&mut |element| {
            let mut kind = element.kind().clone();
            let mut kind_changed = false;
            let mut own = element.own().clone();
            for (index, (name, value)) in removed.iter().enumerate() {
                let mut used = swap_props(&mut own, name, *value) > 0;
                if let Some(new) = kind_without(&kind, name, *value) {
                    kind = new;
                    kind_changed = true;
                    used = true;
                }
                counts[index] += usize::from(used);
            }
            if kind_changed {
                ops.push(Op::SetElementKind {
                    scene: scene.id.clone(),
                    id: *element.id(),
                    kind,
                });
            }
            if &own != element.own() {
                ops.push(Op::SetElementStyle {
                    scene: scene.id.clone(),
                    id: *element.id(),
                    style: element.style().map(str::to_string),
                    own,
                });
            }
            for (property, track) in element.tracks() {
                let mut track = track.clone();
                let mut track_changed = false;
                for key in &mut track {
                    let colors: Vec<&mut ColorRef> = match &mut key.v {
                        Value::Color(color) => vec![color],
                        Value::Linear(gradient) => {
                            std::sync::Arc::make_mut(gradient).colors_mut().collect()
                        }
                        _ => Vec::new(),
                    };
                    for color in colors {
                        for (index, (name, value)) in removed.iter().enumerate() {
                            if swap(color, name, *value) {
                                counts[index] += 1;
                                track_changed = true;
                            }
                        }
                    }
                }
                if track_changed {
                    ops.push(Op::SetTrack {
                        scene: scene.id.clone(),
                        id: *element.id(),
                        property: *property,
                        track,
                    });
                }
            }
        });
    }
    (ops, counts)
}

fn swap_number(value: &mut Option<NumberRef>, name: &str, last: Coord) -> usize {
    if matches!(value, Some(NumberRef::Named(n)) if n == name) {
        *value = Some(NumberRef::Literal(last));
        1
    } else {
        0
    }
}

/// Writes the last value of each of the `removed` constants where a style names it, and returns
/// how many uses each had, in the order given.
pub fn replace_removed_constants_in_styles(
    styles: &mut [(String, Style)],
    removed: &[(String, ConstValue)],
) -> Vec<usize> {
    let mut counts = vec![0usize; removed.len()];
    for (_, style) in styles {
        let props = &mut style.props;
        for (index, (name, value)) in removed.iter().enumerate() {
            counts[index] += match value {
                ConstValue::Color(color) => swap_props(props, name, *color),
                ConstValue::Number(number) => {
                    let Ok(last) = Coord::from_f64(number.to_f64()) else {
                        continue;
                    };
                    [
                        &mut props.stroke_width,
                        &mut props.dash_offset,
                        &mut props.corner_radius,
                        &mut props.start_head_size,
                        &mut props.end_head_size,
                        &mut props.size,
                    ]
                    .into_iter()
                    .map(|field| swap_number(field, name, last))
                    .sum()
                }
                ConstValue::Dash(lengths) => {
                    if matches!(&props.dash, Some(DashRef::Named(n)) if n == name) {
                        props.dash = Some(DashRef::Literal(lengths.clone()));
                        1
                    } else {
                        0
                    }
                }
                ConstValue::Bool(_) | ConstValue::Str(_) | ConstValue::Point(..) => 0,
            };
        }
    }
    counts
}

/// The properties set by `name` and the styles it is based on, built-in styles left out: what an
/// element or a dependent style loses when `name` is removed. Numbers and dashes are literal,
/// and a color constant that `new` no longer has is replaced by its value.
fn chain_props(old: &Settings, new: &Settings, name: &str) -> StyleProps {
    let mut props = StyleProps::default();
    for link in chain(old, name).0 {
        if let Some(style) = old.style(&link).filter(|_| !is_builtin(&link)) {
            props = props.merge_over(&with_values(old, &style.props));
        }
    }
    let gone: Vec<String> = {
        let mut gone = Vec::new();
        props.color_names(|color| {
            if !new.defines(&ColorRef::Named(color.to_string())) {
                gone.push(color.to_string());
            }
        });
        gone
    };
    for color in gone {
        let value = old.resolve(&ColorRef::Named(color.clone()));
        swap_props(&mut props, &color, value);
    }
    props
}

/// The ops that move the users of the `removed` styles to the built-in style of their kind,
/// setting on each what the removed style gave it, with how many elements used each. The scenes
/// are changed as the ops change them.
fn detach_users(
    scenes: &mut [Scene],
    old: &Settings,
    new: &Settings,
    removed: &[String],
) -> (Vec<Op>, Vec<usize>) {
    let mut ops = Vec::new();
    let mut counts = vec![0usize; removed.len()];
    let looks: HashMap<&str, (usize, StyleProps)> = removed
        .iter()
        .enumerate()
        .map(|(index, name)| (name.as_str(), (index, chain_props(old, new, name))))
        .collect();
    fn visit(elements: &mut [Element], change: &mut impl FnMut(&mut Element)) {
        for element in elements {
            change(element);
            visit(&mut element.children, change);
        }
    }
    for scene in scenes {
        let scene_id = scene.id.clone();
        visit(&mut scene.elements, &mut |element| {
            let Some((index, look)) = element.style().and_then(|name| looks.get(name)) else {
                return;
            };
            let applicable =
                look.retain(|member| StyleProps::applies_to(member, element.kind(), false));
            element.own = element.own.merge_over(&applicable);
            element.style = None;
            counts[*index] += 1;
            ops.push(Op::SetElementStyle {
                scene: scene_id.clone(),
                id: element.id,
                style: None,
                own: element.own.clone(),
            });
        });
    }
    (ops, counts)
}

/// Gives each style based on a removed one the properties it took from it, and its base.
fn detach_dependants(old: &Settings, new: &mut Settings, removed: &[String]) {
    let snapshot = new.clone();
    for (_, style) in &mut new.styles {
        let mut seen = Vec::new();
        while let Some(base) = style.base.clone()
            && removed.contains(&base)
            && !seen.contains(&base)
            && let Some(gone) = old.style(&base)
        {
            let mut props = with_values(old, &gone.props);
            let mut colors = Vec::new();
            props.color_names(|color| colors.push(color.to_string()));
            for color in colors {
                if !snapshot.defines(&ColorRef::Named(color.clone())) {
                    let value = old.resolve(&ColorRef::Named(color.clone()));
                    swap_props(&mut props, &color, value);
                }
            }
            style.props = style.props.merge_over(&props);
            style.base = gone.base.clone();
            seen.push(base);
        }
    }
}

/// What removing styles and constants takes with it.
#[derive(Debug, Default)]
pub struct Kept {
    /// The ops that go before the settings change.
    pub ops: Vec<Op>,
    /// Removed styles that elements used, with how many.
    pub styles: Vec<(String, usize)>,
    /// Constants removed or retyped while in use: the name, how many uses now hold its last
    /// value, and that value.
    pub constants: Vec<(String, usize, ConstValue)>,
}

/// For a change of settings from `old` to `new` on `scenes`: keeps the look of everything that
/// used a style or a constant that `new` no longer has (or has with another type). Rewrites the
/// uses in `new`, and returns the ops for the uses in scenes. A built-in style that is removed
/// is not kept: its kind falls back to the built-in values.
pub fn keep_looks(scenes: &[Scene], old: &Settings, new: &mut Settings) -> Kept {
    let mut kept = Kept::default();
    let styles: Vec<String> = old
        .styles
        .iter()
        .map(|(name, _)| name.clone())
        .filter(|name| !is_builtin(name) && new.style(name).is_none())
        .collect();
    let constants: Vec<(String, ConstValue)> = old
        .constants
        .iter()
        .filter(|(name, value)| {
            new.constant(name)
                .is_none_or(|now| std::mem::discriminant(now) != std::mem::discriminant(value))
        })
        .cloned()
        .collect();
    if styles.is_empty() && constants.is_empty() {
        return kept;
    }
    let mut changed: Vec<Scene> = scenes.to_vec();
    if !styles.is_empty() {
        let (ops, counts) = detach_users(&mut changed, old, new, &styles);
        kept.ops = ops;
        detach_dependants(old, new, &styles);
        kept.styles = styles
            .into_iter()
            .zip(counts)
            .filter(|(_, count)| *count > 0)
            .collect();
    }
    let colors: Vec<(String, Color)> = constants
        .iter()
        .filter_map(|(name, value)| Some((name.clone(), value.color()?)))
        .collect();
    let (ops, in_scenes) = replace_removed_colors(&changed, &colors);
    kept.ops.extend(ops);
    let in_styles = replace_removed_constants_in_styles(&mut new.styles, &constants);
    let mut background = vec![0usize; constants.len()];
    for (index, (name, value)) in constants.iter().enumerate() {
        if let Some(color) = value.color() {
            background[index] = usize::from(swap(&mut new.background, name, color));
        }
    }
    kept.constants = constants
        .into_iter()
        .enumerate()
        .map(|(index, (name, value))| {
            let scene_uses = colors
                .iter()
                .position(|(n, _)| *n == name)
                .map_or(0, |at| in_scenes[at]);
            let count = scene_uses + in_styles[index] + background[index];
            (name, count, value)
        })
        .filter(|(_, count, _)| *count > 0)
        .collect();
    kept
}
