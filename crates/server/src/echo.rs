//! Formats GUI edits as equivalent console commands.

use ff2_core::key_edit::{KeyEdit, KeyPick};
use ff2_core::{Coord, Direction, Ease, ElementId, Lifetime, Property, Rect, Scene};

/// The expression naming these elements of the current scene.
pub fn target(ids: &[ElementId]) -> String {
    match ids {
        [one] => one.to_string(),
        many => {
            let quoted: Vec<String> = many.iter().map(|id| format!("\"{id}\"")).collect();
            format!("scene.pick({})", quoted.join(", "))
        }
    }
}

/// `rect1.duplicate()`, or the selection's, with the answer about drawing files when one was
/// given ("share"; "copy" is the default and is not written).
pub fn duplicate(ids: &[ElementId], drawings: Option<&str>) -> String {
    match drawings {
        Some(choice) => format!("{}.duplicate(drawings=\"{choice}\")", target(ids)),
        None => format!("{}.duplicate()", target(ids)),
    }
}

/// What Ctrl+drag of the selection echoes: the copies, moved by the drag.
pub fn duplicate_and_move(
    ids: &[ElementId],
    drawings: Option<&str>,
    dx: Coord,
    dy: Coord,
) -> String {
    format!("{}.move({dx}, {dy})", duplicate(ids, drawings))
}

/// `paste()`, with the answer about drawing files when one was given.
pub fn paste(drawings: Option<&str>) -> String {
    match drawings {
        Some(choice) => format!("paste(drawings=\"{choice}\")"),
        None => "paste()".to_string(),
    }
}

/// `rect1.send_forward()` and its three siblings, on one element or the selection.
pub fn reorder(ids: &[ElementId], member: &str) -> String {
    format!("{}.{member}()", target(ids))
}

pub fn move_elements(ids: &[ElementId], dx: Coord, dy: Coord) -> String {
    format!("{}.move({dx}, {dy})", target(ids))
}

/// Putting elements into a new group, row or column.
#[allow(dead_code)] // For the GUI's grouping actions (feature 010), which echo through it.
pub fn group(direction: Option<Direction>, ids: &[ElementId]) -> String {
    let constructor = match direction {
        Some(Direction::Row) => "Row",
        Some(Direction::Column) => "Column",
        None => "Group",
    };
    let names: Vec<String> = ids.iter().map(ElementId::to_string).collect();
    format!("{constructor}({})", names.join(", "))
}

pub fn draw(x: Coord, y: Coord, rect: &Rect) -> String {
    format!("Rect(x={x}, y={y}, w={}, h={})", rect.w(), rect.h())
}

pub fn ellipse(x: Coord, y: Coord, w: impl std::fmt::Display, h: impl std::fmt::Display) -> String {
    format!("Ellipse(x={x}, y={y}, w={w}, h={h})")
}

/// `Line(x=…, y=…, x2=…, y2=…)`, with the end on the slide as the console takes it.
pub fn line(x: Coord, y: Coord, dx: Coord, dy: Coord) -> String {
    format!("Line(x={x}, y={y}, x2={}, y2={})", x + dx, y + dy)
}

pub fn image(path: &str, x: Coord, y: Coord, w: Option<Coord>, h: Option<Coord>) -> String {
    let mut text = format!("Image({}, x={x}, y={y}", literal(path));
    if let Some(w) = w {
        text.push_str(&format!(", w={w}"));
    }
    if let Some(h) = h {
        text.push_str(&format!(", h={h}"));
    }
    text.push(')');
    text
}

/// The console constructor for an element a draw gesture made (R-05).
pub fn shape(element: &ff2_core::Element) -> Option<String> {
    let ff2_core::Placement::Absolute { x, y } = element.placement() else {
        return None;
    };
    let (x, y) = (*x, *y);
    Some(match element.kind() {
        ff2_core::ElementKind::Rect(rect) => draw(x, y, rect),
        ff2_core::ElementKind::Ellipse(e) => ellipse(x, y, e.w(), e.h()),
        // A straight two-node path from its origin is what the line tool draws.
        ff2_core::ElementKind::Path(p) if !p.is_pinned() && !p.shows_heads() => {
            let [first, last] = p.shape().nodes() else {
                return None;
            };
            let corner = |n: &ff2_core::Node| n.in_handle().is_none() && n.out_handle().is_none();
            if p.shape().is_closed()
                || (first.x(), first.y()) != (ff2_core::Coord::ZERO, ff2_core::Coord::ZERO)
                || !corner(first)
                || !corner(last)
            {
                return None;
            }
            line(x, y, last.x(), last.y())
        }
        ff2_core::ElementKind::Image(i) => image(i.path(), x, y, i.w(), i.h()),
        _ => return None,
    })
}

/// `column1.add(Rect(w=…, h=…), 1)` for a shape a draw gesture made inside a row or column.
pub fn shape_in(group: &ElementId, index: usize, element: &ff2_core::Element) -> Option<String> {
    let made = match element.kind() {
        ff2_core::ElementKind::Rect(rect) => format!("Rect(w={}, h={})", rect.w(), rect.h()),
        ff2_core::ElementKind::Ellipse(e) => format!("Ellipse(w={}, h={})", e.w(), e.h()),
        ff2_core::ElementKind::Image(i) => {
            let mut text = format!("Image({}", literal(i.path()));
            if let Some(w) = i.w() {
                text.push_str(&format!(", w={w}"));
            }
            if let Some(h) = i.h() {
                text.push_str(&format!(", h={h}"));
            }
            text.push(')');
            text
        }
        _ => return None,
    };
    Some(format!("{group}.add({made}, {index})"))
}

/// `column1.add(Text("Hello"), 1)` for a text or code the tool made inside a row or column.
pub fn text_in(group: &ElementId, index: usize, source: &str, language: Option<&str>) -> String {
    let made = match language {
        None => format!("Text({})", literal(source)),
        Some("text") => format!("Code({})", literal(source)),
        Some(language) => format!("Code({}, language={})", literal(source), literal(language)),
    };
    format!("{group}.add({made}, {index})")
}

/// Text as a Python string literal.
pub fn literal(text: &str) -> String {
    serde_json::to_string(text).expect("strings always serialize")
}

/// `Text("Hello", x=120, y=80)` for the text tool.
pub fn text(markup: &str, x: Coord, y: Coord) -> String {
    format!("Text({}, x={x}, y={y})", literal(markup))
}

/// `Code("x = 1", x=…, y=…)`, with `language=` unless it is `text`.
pub fn code(source: &str, language: &str, x: Coord, y: Coord) -> String {
    let language = if language == "text" {
        String::new()
    } else {
        format!(", language={}", literal(language))
    };
    format!("Code({}{language}, x={x}, y={y})", literal(source))
}

pub fn rename_element(id: &ElementId, name: Option<&str>) -> String {
    match name {
        Some(name) => format!("{id}.name = \"{name}\""),
        None => format!("{id}.name = None"),
    }
}

pub fn rename_cue(index: usize, name: Option<&str>) -> String {
    match name {
        Some(name) => format!("scene.segments[{index}].cue = \"{name}\""),
        None => format!("scene.segments[{index}].cue = None"),
    }
}

pub fn delete_cue(index: usize) -> String {
    format!("scene.segments[{index}].delete_cue()")
}

/// Fixed changes to a lifetime, with numbers as the console counts them.
pub fn lifetime(
    id: &ElementId,
    old: &Lifetime,
    new: &Lifetime,
    from: Option<u32>,
    to: Option<u32>,
) -> String {
    let number = |index: Option<u32>| index.map_or("None".to_string(), |i| (i + 1).to_string());
    let mut lines = Vec::new();
    if old.from != new.from {
        lines.push(format!("{id}.born = {}", number(from)));
    }
    if old.to != new.to {
        lines.push(format!("{id}.dies = {}", number(to)));
    }
    lines.join("\n")
}

pub fn born_here(ids: &[ElementId], fade: bool) -> String {
    let argument = if fade { "" } else { "fade=None" };
    format!("{}.born_here({argument})", target(ids))
}

pub fn add_scene(name: &str) -> String {
    format!("project.add_scene(\"{name}\")")
}

fn scene(name: &str) -> String {
    format!("project.scenes[\"{name}\"]")
}

pub fn duplicate_scene(source: &str, name: &str, with_history: bool) -> String {
    let history = if with_history { ", history=True" } else { "" };
    format!("{}.duplicate(\"{name}\"{history})", scene(source))
}

pub fn rename_scene(old: &str, new: &str) -> String {
    format!("{}.name = \"{new}\"", scene(old))
}

pub fn move_scene(name: &str, index: usize) -> String {
    format!("{}.move_to({index})", scene(name))
}

pub fn delete_scene(name: &str) -> String {
    format!("{}.delete()", scene(name))
}

/// Opening an image in its program.
pub fn edit(id: &ElementId) -> String {
    format!("{id}.edit()")
}

/// Creating a drawing from the dialog, centered on the slide.
pub fn new_drawing(name: Option<&str>, w: f64, h: f64) -> String {
    let size = format!(
        "w={}, h={}",
        Coord::from_f64(w).unwrap_or_default(),
        Coord::from_f64(h).unwrap_or_default()
    );
    match name {
        Some(name) => format!("Drawing(\"{name}\", {size})"),
        None => format!("Drawing({size})"),
    }
}

/// Seconds as the console takes them: at least one decimal, at most three.
fn seconds(ms: f64) -> String {
    let text = format!("{:.3}", ms / 1000.0);
    let trimmed = text.trim_end_matches('0');
    if trimmed.ends_with('.') {
        format!("{trimmed}0")
    } else {
        trimmed.to_string()
    }
}

/// An easing as the console names it.
pub fn ease_label(ease: Ease) -> &'static str {
    match ease {
        Ease::Linear => "linear",
        Ease::EaseIn => "ease-in",
        Ease::EaseOut => "ease-out",
        Ease::EaseInOut => "ease-in-out",
        Ease::Step => "step",
    }
}

/// The picked times of one element's tracks.
type PickedTracks = Vec<(Property, Vec<u32>)>;

/// A timeline edit of existing keys as console commands: one statement per element and
/// set of properties sharing the same times, with elements that read the same merged into
/// `scene.pick(...)`, joined with `; `. An element whose every key in the segment is picked
/// is written without names or times. Picks are the keys as they were before the edit, all
/// in the playhead's segment.
pub fn key_edit(scene: &Scene, edit: &KeyEdit, picks: &[KeyPick]) -> String {
    let (method, leading) = match edit {
        KeyEdit::Shift { by_ms } => ("shift_keys", Some(seconds(*by_ms as f64))),
        KeyEdit::Stretch { factor, .. } => ("stretch_keys", Some(crate::panel::number(*factor))),
        KeyEdit::Ease { ease } => ("ease_keys", Some(format!("\"{}\"", ease_label(*ease)))),
        KeyEdit::Delete => ("clear_keys", None),
        KeyEdit::AddHere {
            element,
            property,
            at,
            ..
        } => {
            return key_here(element, *property, *at);
        }
        KeyEdit::HoldHere {
            element,
            property,
            at,
            ..
        } => {
            return key_hold(element, *property, *at);
        }
        KeyEdit::AddHereVariable { .. } => return variable_key_edit(scene, edit, picks),
    };
    if picks.iter().any(|p| p.variable.is_some()) {
        return variable_key_edit(scene, edit, picks);
    }
    let trailing = match edit {
        KeyEdit::Stretch { about_ms, .. } => {
            Some(format!("about={}", seconds(f64::from(*about_ms))))
        }
        _ => None,
    };
    // Each element's picked times per property, in first-picked order.
    let mut elements: Vec<(ElementId, PickedTracks)> = Vec::new();
    for pick in picks {
        let index = match elements.iter().position(|(id, _)| *id == pick.element) {
            Some(index) => index,
            None => {
                elements.push((pick.element.clone(), Vec::new()));
                elements.len() - 1
            }
        };
        let tracks = &mut elements[index].1;
        match tracks.iter_mut().find(|(p, _)| *p == pick.property) {
            Some((_, times)) => {
                if !times.contains(&pick.at) {
                    times.push(pick.at);
                }
            }
            None => tracks.push((pick.property, vec![pick.at])),
        }
    }
    let segment = picks.first().map(|p| p.segment.clone());
    // (element, arguments) in order.
    let mut statements: Vec<(ElementId, String)> = Vec::new();
    for (id, tracks) in &mut elements {
        for (_, times) in tracks.iter_mut() {
            times.sort_unstable();
        }
        let whole = scene.element(id).is_some_and(|element| {
            element.tracks().iter().all(|(property, track)| {
                let all: Vec<u32> = track
                    .iter()
                    .filter(|k| Some(&k.seg) == segment.as_ref())
                    .map(|k| k.at)
                    .collect();
                let picked = tracks
                    .iter()
                    .find(|(p, _)| p == property)
                    .map(|(_, t)| t.clone())
                    .unwrap_or_default();
                let mut all = all;
                all.sort_unstable();
                all == picked
            })
        });
        let mut groups: Vec<(Vec<Property>, Vec<u32>)> = Vec::new();
        if whole {
            groups.push((Vec::new(), Vec::new()));
        } else {
            for (property, times) in tracks.iter() {
                match groups.iter_mut().find(|(_, t)| t == times) {
                    Some((names, _)) => names.push(*property),
                    None => groups.push((vec![*property], times.clone())),
                }
            }
        }
        for (names, times) in groups {
            let mut arguments: Vec<String> = leading.iter().cloned().collect();
            arguments.extend(names.iter().map(|p| format!("\"{}\"", p.name())));
            if let Some(about) = &trailing {
                arguments.push(about.clone());
            }
            match times.as_slice() {
                [] => {}
                [one] => arguments.push(format!("at={}", seconds(f64::from(*one)))),
                many => arguments.push(format!(
                    "at=[{}]",
                    many.iter()
                        .map(|t| seconds(f64::from(*t)))
                        .collect::<Vec<_>>()
                        .join(", ")
                )),
            }
            statements.push((id.clone(), arguments.join(", ")));
        }
    }
    // Merge elements whose statements read the same.
    let mut merged: Vec<(Vec<ElementId>, String)> = Vec::new();
    for (id, arguments) in statements {
        match merged.iter_mut().find(|(_, a)| *a == arguments) {
            Some((ids, _)) => ids.push(id),
            None => merged.push((vec![id], arguments)),
        }
    }
    merged
        .into_iter()
        .map(|(ids, arguments)| format!("{}.{method}({arguments})", target(&ids)))
        .collect::<Vec<_>>()
        .join("; ")
}

/// Adding a key that repeats the previous key's value, so the property stays still until then.
pub fn key_hold(id: &ElementId, property: Property, at: u32) -> String {
    format!(
        "{id}.key(\"{}\", at={}, hold=True)",
        property.name(),
        seconds(f64::from(at))
    )
}

/// Wait or Remove time at a moment of the playhead's segment.
pub fn change_time(insert: bool, amount_ms: f64, at_ms: u32) -> String {
    let method = if insert { "insert_time" } else { "remove_time" };
    format!(
        "scene.{method}({}, at={})",
        seconds(f64::from(ff2_core::timeline::round_to_frame(amount_ms))),
        seconds(f64::from(at_ms))
    )
}

/// Adding a key that holds the value at its moment.
pub fn key_here(id: &ElementId, property: Property, at: u32) -> String {
    format!(
        "{id}.key(\"{}\", at={})",
        property.name(),
        seconds(f64::from(at))
    )
}

#[cfg(test)]
mod key_edit_tests {
    use super::*;
    use ff2_core::{
        Color, Coord, Element, ElementKind, Key, Placement, Ratio, Rect, SceneId, Segment,
        SegmentId, Value,
    };

    fn key(at: u32) -> Key {
        Key {
            seg: SegmentId::new(1),
            at,
            v: Value::Number(Ratio::from_f64(1.0).unwrap()),
            ease: Ease::Linear,
        }
    }

    fn rect(n: u64, tracks: &[(Property, &[u32])]) -> Element {
        let mut element = Element::new(
            ElementId::new("rect", n),
            Placement::origin(),
            ElementKind::Rect(Rect::new(
                (Coord::from_pixels(10), Coord::from_pixels(10)),
                Color::from_rgba8(0, 0, 0, 255),
                None,
                Coord::ZERO,
            )),
        );
        for (property, times) in tracks {
            element = element.with_track(*property, times.iter().map(|t| key(*t)).collect());
        }
        element
    }

    fn scene() -> Scene {
        Scene::new(
            SceneId::parse("a").unwrap(),
            "a".to_string(),
            vec![
                rect(
                    1,
                    &[
                        (Property::X, &[0, 500, 1000]),
                        (Property::Y, &[0, 600, 1000]),
                    ],
                ),
                rect(2, &[(Property::Opacity, &[300])]),
                rect(3, &[(Property::Opacity, &[300])]),
            ],
        )
        .with_segments(vec![Segment::new(SegmentId::new(1), None)])
    }

    fn pick(n: u64, property: Property, at: u32) -> KeyPick {
        KeyPick {
            element: ElementId::new("rect", n),
            property,
            variable: None,
            segment: SegmentId::new(1),
            at,
        }
    }

    #[test]
    fn a_drag_names_the_keys_it_moved() {
        let picks = [pick(1, Property::X, 500), pick(1, Property::X, 1000)];
        assert_eq!(
            key_edit(&scene(), &KeyEdit::Shift { by_ms: 200 }, &picks),
            "rect1.shift_keys(0.2, \"x\", at=[0.5, 1.0])"
        );
    }

    #[test]
    fn a_whole_element_is_written_without_names_or_times() {
        let picks: Vec<KeyPick> = [0, 500, 1000]
            .iter()
            .map(|t| pick(1, Property::X, *t))
            .chain([0, 600, 1000].iter().map(|t| pick(1, Property::Y, *t)))
            .chain([pick(2, Property::Opacity, 300)])
            .collect();
        assert_eq!(
            key_edit(&scene(), &KeyEdit::Shift { by_ms: 500 }, &picks),
            "scene.pick(\"rect1\", \"rect2\").shift_keys(0.5)"
        );
    }

    #[test]
    fn ease_delete_and_stretch_read_as_their_members() {
        assert_eq!(
            key_edit(
                &scene(),
                &KeyEdit::Ease {
                    ease: Ease::EaseOut
                },
                &[pick(1, Property::X, 1000)]
            ),
            "rect1.ease_keys(\"ease-out\", \"x\", at=1.0)"
        );
        let picks = [
            pick(1, Property::X, 500),
            pick(2, Property::Opacity, 300),
            pick(3, Property::Opacity, 300),
        ];
        assert_eq!(
            key_edit(&scene(), &KeyEdit::Delete, &picks),
            "rect1.clear_keys(\"x\", at=0.5); scene.pick(\"rect2\", \"rect3\").clear_keys()"
        );
        let picks = [
            pick(1, Property::X, 0),
            pick(1, Property::X, 500),
            pick(1, Property::Y, 0),
            pick(1, Property::Y, 500),
        ];
        let mut stretched = scene();
        stretched = Scene::new(
            stretched.id().clone(),
            "a".to_string(),
            vec![rect(
                1,
                &[
                    (Property::X, &[0, 500, 900]),
                    (Property::Y, &[0, 500, 1000]),
                ],
            )],
        )
        .with_segments(vec![Segment::new(SegmentId::new(1), None)]);
        assert_eq!(
            key_edit(
                &stretched,
                &KeyEdit::Stretch {
                    factor: 1.5,
                    about_ms: 0
                },
                &picks
            ),
            "rect1.stretch_keys(1.5, \"x\", \"y\", about=0.0, at=[0.0, 0.5])"
        );
    }

    #[test]
    fn a_key_added_here_reads_as_key() {
        assert_eq!(
            key_here(&ElementId::new("rect", 1), Property::X, 300),
            "rect1.key(\"x\", at=0.3)"
        );
    }

    #[test]
    fn a_negative_shift_keeps_its_sign() {
        assert_eq!(
            key_edit(
                &scene(),
                &KeyEdit::Shift { by_ms: -500 },
                &[pick(1, Property::X, 1000)]
            ),
            "rect1.shift_keys(-0.5, \"x\", at=1.0)"
        );
    }
}

#[cfg(test)]
mod group_tests {
    use super::*;

    #[test]
    fn groups_echo_as_their_constructor() {
        let ids = [ElementId::new("rect", 1), ElementId::new("text", 2)];
        assert_eq!(group(None, &ids), "Group(rect1, text2)");
        assert_eq!(group(Some(Direction::Row), &ids), "Row(rect1, text2)");
        assert_eq!(group(Some(Direction::Column), &ids), "Column(rect1, text2)");
    }
}

#[cfg(test)]
mod copy_tests {
    use super::*;

    fn coord(v: f64) -> Coord {
        Coord::from_f64(v).unwrap()
    }

    #[test]
    fn a_ctrl_drag_echoes_the_duplicate_and_the_move() {
        let one = [ElementId::new("rect", 1)];
        assert_eq!(
            duplicate_and_move(&one, None, coord(200.0), coord(0.0)),
            "rect1.duplicate().move(200, 0)"
        );
        let two = [ElementId::new("rect", 1), ElementId::new("text", 2)];
        assert_eq!(
            duplicate_and_move(&two, Some("share"), coord(-10.0), coord(35.5)),
            "scene.pick(\"rect1\", \"text2\").duplicate(drawings=\"share\").move(-10, 35.5)"
        );
    }

    #[test]
    fn duplicate_paste_and_reorder_echo_their_console_forms() {
        let one = [ElementId::new("rect", 1)];
        assert_eq!(duplicate(&one, None), "rect1.duplicate()");
        assert_eq!(paste(None), "paste()");
        assert_eq!(paste(Some("share")), "paste(drawings=\"share\")");
        assert_eq!(reorder(&one, "send_to_front"), "rect1.send_to_front()");
    }
}

/// A timeline edit of a variable's keys as console commands (feature 017). Moving or stretching
/// keys has no command of its own, so it is written as a comment.
fn variable_key_edit(scene: &Scene, edit: &KeyEdit, picks: &[KeyPick]) -> String {
    let who = |id: &ElementId| {
        if id.as_str() == ff2_core::key_edit::SLIDE_OWNER {
            "slide".to_string()
        } else {
            id.to_string()
        }
    };
    let segment_number = |pick: &KeyPick| {
        scene
            .segment_index(&pick.segment)
            .map_or(1, |index| index + 1)
    };
    match edit {
        KeyEdit::AddHereVariable {
            element,
            name,
            segment,
            at,
            ..
        } => {
            let index = scene.segment_index(segment).map_or(1, |i| i + 1);
            let var = format!("{}.vars.{name}", who(element));
            format!(
                "{var}.key({var}.value, at={}, segment={index})",
                seconds(f64::from(*at))
            )
        }
        KeyEdit::Ease { ease } => picks
            .iter()
            .filter_map(|pick| {
                Some(format!(
                    "{}.vars.{}.ease_key(\"{}\", {}, {})",
                    who(&pick.element),
                    pick.variable.as_ref()?,
                    ease_label(*ease),
                    seconds(f64::from(pick.at)),
                    segment_number(pick)
                ))
            })
            .collect::<Vec<_>>()
            .join("; "),
        KeyEdit::Delete => picks
            .iter()
            .filter_map(|pick| {
                Some(format!(
                    "{}.vars.{}.remove_key({}, {})",
                    who(&pick.element),
                    pick.variable.as_ref()?,
                    seconds(f64::from(pick.at)),
                    segment_number(pick)
                ))
            })
            .collect::<Vec<_>>()
            .join("; "),
        _ => {
            let names: Vec<String> = picks
                .iter()
                .filter_map(|p| Some(format!("{}.vars.{}", who(&p.element), p.variable.as_ref()?)))
                .collect();
            format!("# moved the keys of {}", names.join(", "))
        }
    }
}
