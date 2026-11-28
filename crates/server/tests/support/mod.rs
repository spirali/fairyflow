#![allow(dead_code)]

pub mod code;
pub mod generators;
pub mod layout;

use fairyflow_server::protocol::{ClientMessage, ServerMessage, Tool};
use fairyflow_server::session::Session;
use std::fs;
use std::path::Path;

pub fn session_at(root: &Path) -> Session {
    let project = fairyflow_project::open_or_create(root).expect("project opens");
    let mut session = Session::new(project);
    session.client_connected();
    session.handle(ClientMessage::Viewport {
        width: 960.0,
        height: 540.0,
        dpr: 1.0,
    });
    session
}

pub fn down(session: &mut Session, x: f64, y: f64, tool: Tool, extend: bool) {
    session.handle(ClientMessage::PointerDown {
        x,
        y,
        tool,
        extend,
        snap: false,
        alt: false,
        image: None,
        tool_session: 0,
    });
}

pub fn drag(session: &mut Session, from: (f64, f64), to: (f64, f64), tool: Tool) {
    down(session, from.0, from.1, tool, false);
    session.handle(ClientMessage::PointerMove {
        x: to.0,
        y: to.1,
        snap: false,
        constrain: false,
        alt: false,
    });
    session.handle(ClientMessage::PointerUp {
        x: to.0,
        y: to.1,
        snap: false,
        constrain: false,
        alt: false,
    });
}

/// Draws a rectangle spanning `(x, y)` to `(x + 100, y + 100)`.
pub fn draw(session: &mut Session, x: f64, y: f64) {
    drag(session, (x, y), (x + 100.0, y + 100.0), Tool::Rect);
}

/// The element ID written `text`, as a client message carries it.
#[allow(dead_code)]
pub fn eid(text: &str) -> fairyflow_core::ElementId {
    fairyflow_core::ElementId::parse(text).expect("an element ID")
}

pub fn element_ids(session: &Session) -> Vec<String> {
    let scene = session.document().scene(session.current_scene()).unwrap();
    scene
        .elements()
        .iter()
        .map(|e| e.id().to_string())
        .collect()
}

pub fn snapshot(root: &Path) -> Vec<(String, Vec<u8>)> {
    let mut files = vec![];
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let name = path.strip_prefix(root).unwrap().display().to_string();
                files.push((name, fs::read(path).unwrap()));
            }
        }
    }
    files.sort();
    files
}

pub fn refusals(session: &mut Session) -> Vec<String> {
    session
        .take_outbound()
        .into_iter()
        .filter_map(|m| match m {
            ServerMessage::Refused { reason, .. } => Some(reason),
            _ => None,
        })
        .collect()
}

pub fn rect_position(session: &Session, id: &str) -> (f64, f64) {
    let id = fairyflow_core::ElementId::parse(id).unwrap();
    let scene = session.document().scene(session.current_scene()).unwrap();
    let fairyflow_core::Placement::Absolute { x, y } = scene.element(&id).unwrap().placement()
    else {
        panic!("{id} has a relation");
    };
    (x.to_f64(), y.to_f64())
}

/// Gives an element of the current scene a solid stroke `width` wide, dressed by `change`.
#[allow(dead_code)]
pub fn stroked(
    session: &mut Session,
    id: &str,
    width: i32,
    change: impl FnOnce(&mut fairyflow_core::Stroke),
) {
    let scene = session.current_scene().clone();
    let id = fairyflow_core::ElementId::parse(id).unwrap();
    let element = session.document().scene(&scene).unwrap().element(&id);
    let mut stroke = fairyflow_core::Stroke::solid(
        fairyflow_core::Color::from_rgba8(255, 255, 255, 255),
        fairyflow_core::Coord::from_pixels(width),
    );
    change(&mut stroke);
    let element = element.unwrap();
    let mut own = element.own().clone();
    own.stroke_color = Some(stroke.color);
    own.stroke_width = Some(fairyflow_core::NumberRef::Literal(stroke.width));
    own.dash = Some(fairyflow_core::DashRef::Literal(stroke.dash));
    own.dash_offset = Some(fairyflow_core::NumberRef::Literal(stroke.dash_offset));
    own.line_cap = Some(stroke.line_cap);
    let style = element.style().map(str::to_string);
    session
        .commit_for_tests(vec![fairyflow_core::Op::SetElementStyle {
            scene,
            id,
            style,
            own,
        }])
        .unwrap();
}

/// Sets the font of an element on itself.
#[allow(dead_code)]
pub fn font_op(session: &Session, id: &str, font: &str) -> fairyflow_core::Op {
    let scene = session.current_scene().clone();
    let id = fairyflow_core::ElementId::parse(id).unwrap();
    let element = session.document().scene(&scene).unwrap().element(&id);
    let element = element.unwrap();
    let mut own = element.own().clone();
    own.font = Some(font.to_string());
    let style = element.style().map(str::to_string);
    fairyflow_core::Op::SetElementStyle {
        scene,
        id,
        style,
        own,
    }
}

#[allow(dead_code)]
pub fn pixels(lengths: &[i32]) -> Vec<fairyflow_core::Coord> {
    lengths
        .iter()
        .map(|l| fairyflow_core::Coord::from_pixels(*l))
        .collect()
}
