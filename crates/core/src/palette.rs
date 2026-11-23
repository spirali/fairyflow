//! Project colors removed while in use (feature 015, R-10): each use becomes the color's last
//! value, as ops that go in the same transaction as the settings change.

use crate::color::{Color, ColorRef};
use crate::model::{ElementKind, Scene};
use crate::op::Op;
use crate::track::Value;

/// Replaces `name` with `value` in a color.
fn swap(color: &mut ColorRef, name: &str, value: Color) -> bool {
    if color.name() == Some(name) {
        *color = ColorRef::Literal(value);
        true
    } else {
        false
    }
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

/// The kind with every use of `name` replaced, or `None` if it has none.
fn kind_without(kind: &ElementKind, name: &str, value: Color) -> Option<ElementKind> {
    let mut kind = kind.clone();
    let changed = match &mut kind {
        ElementKind::Rect(r) => {
            let fill = r.fill.as_mut().is_some_and(|c| swap(c, name, value));
            let stroke = r
                .stroke
                .as_mut()
                .is_some_and(|s| swap(&mut s.color, name, value));
            fill | stroke
        }
        ElementKind::Ellipse(e) => {
            let fill = e.fill.as_mut().is_some_and(|c| swap(c, name, value));
            let stroke = e
                .stroke
                .as_mut()
                .is_some_and(|s| swap(&mut s.color, name, value));
            fill | stroke
        }
        ElementKind::Path(p) => {
            let fill = p.fill.as_mut().is_some_and(|c| swap(c, name, value));
            let stroke = p
                .stroke
                .as_mut()
                .is_some_and(|s| swap(&mut s.color, name, value));
            fill | stroke
        }
        ElementKind::Text(t) => {
            let color = swap(&mut t.style.color, name, value);
            let spans = swap_markup(&mut t.markup, name, value);
            color | spans
        }
        ElementKind::Code(c) => swap(&mut c.style.color, name, value),
        ElementKind::Image(_) | ElementKind::Group(_) | ElementKind::Component(_) => false,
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
            for (index, (name, value)) in removed.iter().enumerate() {
                if let Some(new) = kind_without(&kind, name, *value) {
                    kind = new;
                    kind_changed = true;
                    counts[index] += 1;
                }
            }
            if kind_changed {
                ops.push(Op::SetElementKind {
                    scene: scene.id.clone(),
                    id: element.id().clone(),
                    kind,
                });
            }
            for (property, track) in element.tracks() {
                let mut track = track.clone();
                let mut track_changed = false;
                for key in &mut track {
                    if let Value::Color(color) = &mut key.v {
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
                        id: element.id().clone(),
                        property: *property,
                        track,
                    });
                }
            }
        });
    }
    (ops, counts)
}
