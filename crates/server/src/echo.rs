//! Formats GUI edits as equivalent console commands.

use crate::python::literal;
use fairyflow_core::edit::{CallArg, CallTarget, CallValue, ConsoleCall};
use fairyflow_core::key_edit::{KeyEdit, KeyPick};
use fairyflow_core::number::seconds;
use fairyflow_core::{Coord, Ease, ElementId, ElementKind, Lifetime, PropKey, Property, Scene};

/// A console call as Python text. Total: every target and argument has a rendering, and text goes
/// through `literal`, so what is echoed runs and gives back the same values (feature 024).
pub fn render(call: &ConsoleCall) -> String {
    fn value(of: &CallValue) -> String {
        match of {
            CallValue::Number(number) => number.to_string(),
            CallValue::Text(text) => literal(text),
            CallValue::Bool(true) => "True".to_string(),
            CallValue::Bool(false) => "False".to_string(),
            CallValue::None => "None".to_string(),
            CallValue::Call(inner) => render(inner),
            CallValue::Ratio(ratio) => crate::panel::number(ratio.to_f64()),
            CallValue::Tuple(items) => {
                let items: Vec<String> = items.iter().map(value).collect();
                format!("({})", items.join(", "))
            }
        }
    }
    let args: Vec<String> = call
        .args
        .iter()
        .map(|arg| match arg {
            CallArg::Positional(v) => value(v),
            CallArg::Named(name, v) => format!("{name}={}", value(v)),
        })
        .collect();
    match &call.target {
        CallTarget::Function { name } => format!("{name}({})", args.join(", ")),
        CallTarget::Method { path, name } => format!("{path}.{name}({})", args.join(", ")),
        CallTarget::Member { path, name } => {
            format!(
                "{path}.{name} = {}",
                args.first().map_or("None", String::as_str)
            )
        }
    }
}

/// A gradient as the console writes it (feature 033): `gradient("a", "b", angle=90)` when the
/// stops are evenly spaced, else `gradient((0, "a"), (0.3, "b"))`; matches `Gradient`'s repr.
pub fn gradient(gradient: &fairyflow_core::Gradient) -> String {
    render(&fairyflow_core::edit::gradient_call(gradient))
}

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

pub fn image(path: &str, x: Coord, y: Coord, w: Option<Coord>, h: Option<Coord>) -> String {
    render(&fairyflow_core::edit::image_call(path, x, y, w, h))
}

/// A creating call made inside a row or column, which places the element, so it has no
/// position.
pub fn added_in(group: &ElementId, index: usize, made: ConsoleCall) -> String {
    render(&fairyflow_core::edit::add_call(
        &group.to_string(),
        made.without(&["x", "y"]),
        index,
    ))
}

/// The call that makes a text, code or math element holding `source` at a point, with
/// `style=` for a chosen style: `Text("Hello", x=120, y=80)`.
pub fn source_call(
    kind: &ElementKind,
    source: &str,
    x: Coord,
    y: Coord,
    style: Option<&str>,
) -> ConsoleCall {
    use fairyflow_core::edit::{code_call, math_call, text_call};
    match kind {
        ElementKind::Code(code) => code_call(source, code.language(), x, y, style),
        ElementKind::Math(_) => math_call(source, x, y, style),
        _ => text_call(source, x, y, style),
    }
}

/// `rect1.x = expr("box1.right + 10")`.
pub fn set_expression(id: &ElementId, key: PropKey, text: &str) -> String {
    format!("{id}.{} = expr({})", key.name(), literal(text))
}

pub fn rename_element(id: &ElementId, name: Option<&str>) -> String {
    match name {
        Some(name) => format!("{id}.name = {}", literal(name)),
        None => format!("{id}.name = None"),
    }
}

pub fn rename_cue(index: usize, name: Option<&str>) -> String {
    match name {
        Some(name) => format!("scene.segments[{index}].cue = {}", literal(name)),
        None => format!("scene.segments[{index}].cue = None"),
    }
}

pub fn segment_duration(index: usize, ms: u32) -> String {
    format!(
        "scene.segments[{index}].duration = {}",
        seconds(f64::from(ms))
    )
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
    format!("project.add_scene({})", literal(name))
}

fn scene(name: &str) -> String {
    format!("project.scenes[{}]", literal(name))
}

pub fn duplicate_scene(source: &str, name: &str, with_history: bool) -> String {
    let history = if with_history { ", history=True" } else { "" };
    format!("{}.duplicate({}{history})", scene(source), literal(name))
}

pub fn rename_scene(old: &str, new: &str) -> String {
    format!("{}.name = {}", scene(old), literal(new))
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
        Some(name) => format!("Drawing({}, {size})", literal(name)),
        None => format!("Drawing({size})"),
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
                elements.push((pick.element, Vec::new()));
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
    let segment = picks.first().map(|p| p.segment);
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
            statements.push((*id, arguments.join(", ")));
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
        .map(|(ids, arguments)| {
            // The slide camera's keys are the scene's own (feature 036).
            let who = match ids.as_slice() {
                [one] if *one == ElementId::slide_owner() => "scene".to_string(),
                _ => target(&ids),
            };
            format!("{who}.{method}({arguments})")
        })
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
        seconds(f64::from(fairyflow_core::timeline::round_to_frame(
            amount_ms
        ))),
        seconds(f64::from(at_ms))
    )
}

/// Removing a segment's idle tail: Remove time from its latest key to its end.
pub fn remove_idle_time(index: usize, amount_ms: f64, at_ms: u32) -> String {
    format!(
        "scene.remove_time({}, at={}, segment={})",
        seconds(amount_ms),
        seconds(f64::from(at_ms)),
        index + 1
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

    #[test]
    fn a_duration_echoes_in_seconds() {
        assert_eq!(
            segment_duration(1, 1500),
            "scene.segments[1].duration = 1.5"
        );
    }

    use fairyflow_core::{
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
            "rect1.shift_keys(0.2, \"x\", at=[0.5, 1])"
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
            "rect1.ease_keys(\"ease-out\", \"x\", at=1)"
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
            "rect1.stretch_keys(1.5, \"x\", \"y\", about=0, at=[0, 0.5])"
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
            "rect1.shift_keys(-0.5, \"x\", at=1)"
        );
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

/// How a keyed variable or component parameter is written after its element: `vars.hours`, or
/// `params.gap` for a parameter (feature 023).
fn slot(name: &str) -> String {
    if name.starts_with("params.") {
        name.to_string()
    } else {
        format!("vars.{name}")
    }
}

/// A timeline edit of a variable's keys as console commands (feature 017). Moving or stretching
/// keys has no command of its own, so it is written as a comment.
fn variable_key_edit(scene: &Scene, edit: &KeyEdit, picks: &[KeyPick]) -> String {
    let who = |id: &ElementId| {
        if *id == ElementId::slide_owner() {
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
            let var = format!("{}.{}", who(element), slot(name));
            format!(
                "{var}.key({var}.value, at={}, segment={index})",
                seconds(f64::from(*at))
            )
        }
        KeyEdit::Ease { ease } => picks
            .iter()
            .filter_map(|pick| {
                Some(format!(
                    "{}.{}.ease_key(\"{}\", {}, {})",
                    who(&pick.element),
                    slot(pick.variable.as_ref()?),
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
                    "{}.{}.remove_key({}, {})",
                    who(&pick.element),
                    slot(pick.variable.as_ref()?),
                    seconds(f64::from(pick.at)),
                    segment_number(pick)
                ))
            })
            .collect::<Vec<_>>()
            .join("; "),
        _ => {
            let names: Vec<String> = picks
                .iter()
                .filter_map(|p| {
                    Some(format!(
                        "{}.{}",
                        who(&p.element),
                        slot(p.variable.as_ref()?)
                    ))
                })
                .collect();
            format!("# moved the keys of {}", names.join(", "))
        }
    }
}

#[cfg(test)]
mod render_tests {
    use super::*;
    use fairyflow_core::edit::{CallArg, CallTarget, CallValue, ConsoleCall};

    #[test]
    fn a_text_or_code_in_a_run_has_no_position() {
        let group = ElementId::new("column", 1);
        let text = ElementKind::Text(fairyflow_core::Text::new("", Default::default()));
        let code = |language: &str| {
            let style = Default::default();
            ElementKind::Code(fairyflow_core::Code::new("", language, "", style))
        };
        let added = |index, kind: &ElementKind, source, style| {
            let call = source_call(kind, source, Coord::ZERO, Coord::ZERO, style);
            added_in(&group, index, call)
        };
        assert_eq!(
            added(0, &text, "Hi \"you\"", None),
            "column1.add(Text(\"Hi \\\"you\\\"\"), 0)"
        );
        assert_eq!(
            added(1, &code("text"), "x = 1", Some("mono")),
            "column1.add(Code(\"x = 1\", style=\"mono\"), 1)"
        );
        assert_eq!(
            added(2, &code("python"), "x = 1", None),
            "column1.add(Code(\"x = 1\", language=\"python\"), 2)"
        );
    }

    #[test]
    fn an_expression_is_written_as_python_reads_it() {
        // Rust's own escape, `\u{a0}`, is a syntax error in Python.
        assert_eq!(
            set_expression(&ElementId::new("rect", 1), PropKey::X, "\"\u{a0}\""),
            "rect1.x = expr(\"\\\"\u{a0}\\\"\")"
        );
    }

    fn arg(value: CallValue) -> CallArg {
        CallArg::Positional(value)
    }

    #[test]
    fn every_target_and_argument_has_a_rendering() {
        let inner = ConsoleCall::function(
            "Rect",
            vec![CallArg::Named(
                "w",
                CallValue::Number(Coord::from_pixels(40)),
            )],
        );
        let args = vec![
            arg(CallValue::Number(Coord::from_pixels(3))),
            arg(CallValue::Text("a \"quoted\" \\ line\nbreak".to_string())),
            arg(CallValue::Bool(true)),
            arg(CallValue::Bool(false)),
            arg(CallValue::None),
            arg(CallValue::Call(Box::new(inner))),
            CallArg::Named("at", CallValue::Number(Coord::from_pixels(1))),
        ];
        let function = render(&ConsoleCall::function("Make", args.clone()));
        assert_eq!(
            function,
            "Make(3, \"a \\\"quoted\\\" \\\\ line\\nbreak\", True, False, None, Rect(w=40), at=1)"
        );
        let method = render(&ConsoleCall {
            target: CallTarget::Method {
                path: "column1".to_string(),
                name: "add",
            },
            args: args.clone(),
        });
        assert!(method.starts_with("column1.add(3, "), "{method}");
        let member = render(&ConsoleCall {
            target: CallTarget::Member {
                path: "rect1".to_string(),
                name: "fill",
            },
            args: vec![arg(CallValue::Text("red".to_string()))],
        });
        assert_eq!(member, "rect1.fill = \"red\"");
        // Even a member call with no value renders to something that runs.
        let empty = render(&ConsoleCall {
            target: CallTarget::Member {
                path: "rect1".to_string(),
                name: "fill",
            },
            args: Vec::new(),
        });
        assert_eq!(empty, "rect1.fill = None");
    }

    #[test]
    fn a_shape_in_a_run_names_the_run_and_the_slot() {
        let call = fairyflow_core::edit::add_call(
            "column1",
            fairyflow_core::edit::rect_call(
                Coord::ZERO,
                Coord::ZERO,
                Coord::from_pixels(5),
                Coord::from_pixels(6),
                None,
            )
            .without(&["x", "y"]),
            2,
        );
        assert_eq!(render(&call), "column1.add(Rect(w=5, h=6), 2)");
    }
}

#[cfg(test)]
mod gradient_tests {
    use super::gradient;

    fn of(json: serde_json::Value) -> String {
        gradient(&serde_json::from_value(json).unwrap())
    }

    #[test]
    fn even_stops_are_colors_explicit_ones_pairs_and_angle_zero_is_left_out() {
        let even = serde_json::json!({"linear": {"angle": 0, "stops": [[0, "red"], [0.5, "accent"], [1, "#ffffff80"]]}});
        assert_eq!(of(even), r##"gradient("#ff0000", "accent", "#ffffff80")"##);
        let explicit = serde_json::json!({"linear": {"angle": 22.5, "stops": [[0, "black"], [0.3, "black"], [0.3, "white"], [1, "white"]]}});
        assert_eq!(
            of(explicit),
            r##"gradient((0, "#000000"), (0.3, "#000000"), (0.3, "#ffffff"), (1, "#ffffff"), angle=22.5)"##
        );
    }
}
