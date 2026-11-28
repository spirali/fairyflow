//! Editor interactions on a 500-element slide (feature 024, SC-002 to SC-004): a click, an
//! element drag, a selection-box drag, a Properties panel value drag and playback, each through
//! a real `Session` and renderer, as the server's event loop runs them. Browser painting is not
//! included. `--compare <before.json>` prints the relative change of each median and p95.

use fairyflow_server::protocol::{ClientMessage, EditValue, Tool};
use fairyflow_server::render_worker::render_frame;
use fairyflow_server::session::Session;
use serde_json::{Value, json};
use std::path::Path;
use std::time::{Duration, Instant};

const SLIDE: (f64, f64) = (1920.0, 1080.0);
const CLICKS: usize = 40;
const MOVES: usize = 120;
const PLAY_MS: u64 = 3000;

fn rect(id: &str, x: f64, y: f64, w: f64, h: f64, fill: &str) -> Value {
    json!({ "id": id, "name": id, "kind": "rect", "x": x, "y": y, "w": w, "h": h,
            "fill": fill, "corner_radius": 4 })
}

fn ellipse(id: &str, x: f64, y: f64, w: f64, h: f64) -> Value {
    json!({ "id": id, "name": id, "kind": "ellipse", "x": x, "y": y, "w": w, "h": h,
            "fill": "#225588ff" })
}

fn text(id: &str, x: f64, y: f64, markup: &str, size: u32) -> Value {
    json!({ "id": id, "name": id, "kind": "text", "x": x, "y": y, "markup": markup,
            "font": "DejaVu Sans", "size": size, "weight": 400, "italic": false,
            "color": "#ffffffff" })
}

fn arrow(id: &str, x: f64, y: f64, dx: f64, dy: f64) -> Value {
    json!({ "id": id, "name": id, "kind": "path", "x": x, "y": y,
            "shape": { "closed": false, "nodes": [{ "x": 0, "y": 0 }, { "x": dx, "y": dy }] },
            "stroke_color": "#ee9933ff", "stroke_width": 3,
            "end_head": "triangle", "end_head_size": 16,
            "end": [x + dx, y + dy] })
}

fn key(at: u32, v: f64) -> Value {
    json!({ "seg": "s1", "at": at, "v": v, "ease": "ease_in_out" })
}

/// The scene: 500 elements counting group children. Thirty rectangles move during playback.
pub fn scene() -> Value {
    let mut elements = vec![
        text(
            "text1",
            40.0,
            10.0,
            "A slide with five hundred elements",
            40,
        ),
        text(
            "text2",
            40.0,
            60.0,
            "Rectangles, ellipses, groups, a row, a column",
            24,
        ),
        text(
            "text3",
            1000.0,
            60.0,
            "and <text color='#ee9933'>arrows</text>",
            24,
        ),
    ];
    for i in 0..280u32 {
        let (column, row) = (f64::from(i % 20), f64::from(i / 20));
        let (x, y) = (40.0 + column * 92.0, 120.0 + row * 48.0);
        let mut r = rect(&format!("rect{}", i + 1), x, y, 80.0, 40.0, "#968ae0ff");
        if i % 9 == 0 && i / 9 < 30 {
            r["tracks"] = json!({ "x": [key(0, x), key(PLAY_MS as u32, x + 60.0)] });
        }
        elements.push(r);
    }
    for i in 0..100u32 {
        let (column, row) = (f64::from(i % 20), f64::from(i / 20));
        elements.push(ellipse(
            &format!("ellipse{}", i + 1),
            40.0 + column * 92.0,
            800.0 + row * 38.0,
            70.0,
            30.0,
        ));
    }
    for g in 0..20u32 {
        let (x, y) = (
            60.0 + f64::from(g % 10) * 180.0,
            140.0 + f64::from(g / 10) * 300.0,
        );
        elements.push(json!({
            "id": format!("group{}", g + 1), "name": format!("group{}", g + 1), "kind": "group",
            "x": x, "y": y, "rotation": 5,
            "children": [
                rect(&format!("rect{}", 1001 + g), 0.0, 0.0, 120.0, 60.0, "#ffffff40"),
                ellipse(&format!("ellipse{}", 1001 + g), 10.0, 10.0, 40.0, 40.0),
                text(&format!("text{}", 1001 + g), 60.0, 15.0, "in a group", 16),
            ],
        }));
    }
    elements.push(json!({
        "id": "group21", "name": "group21", "kind": "group", "x": 40, "y": 1000,
        "direction": "row", "gap": 12,
        "children": (0..9).map(|i| rect(&format!("rect{}", 2001 + i), 0.0, 0.0, 60.0, 40.0, "#88ccffff"))
            .collect::<Vec<_>>(),
    }));
    elements.push(json!({
        "id": "group22", "name": "group22", "kind": "group", "x": 1800, "y": 10,
        "direction": "column", "gap": 4,
        "children": (0..4).map(|i| rect(&format!("rect{}", 3001 + i), 0.0, 0.0, 60.0, 20.0, "#88ccffff"))
            .collect::<Vec<_>>(),
    }));
    for i in 0..22u32 {
        let x = 60.0 + f64::from(i) * 84.0;
        elements.push(arrow(&format!("path{}", i + 1), x, 790.0, 40.0, -30.0));
    }
    json!({ "schema_version": 9, "id": "many", "name": "many", "elements": elements })
}

/// Counts elements, group children included.
fn count(elements: &[Value]) -> usize {
    elements
        .iter()
        .map(|e| 1 + e["children"].as_array().map_or(0, |c| count(c)))
        .sum()
}

fn project(root: &Path, fixtures: &Path) {
    let scenes = root.join("scenes");
    std::fs::create_dir_all(&scenes).expect("scenes folder");
    let scene = scene();
    assert_eq!(count(scene["elements"].as_array().unwrap()), 500);
    std::fs::write(
        scenes.join("many.json"),
        serde_json::to_string_pretty(&scene).unwrap() + "\n",
    )
    .expect("scene file");
    let fonts = fixtures.join("fonts");
    std::fs::write(
        root.join("project.toml"),
        format!(
            "schema_version = 9\nresolution = [1920, 1080]\nscenes = [\"many\"]\n\n\
             [styles.text]\nfont = \"DejaVu Sans\"\n\n[styles.code]\nfont = \"DejaVu Sans Mono\"\n\n\
             [fonts]\npaths = [{:?}]\n",
            fonts.display().to_string()
        ),
    )
    .expect("manifest");
}

fn session(root: &Path) -> Session {
    let project = fairyflow_project::open_or_create(root).expect("project opens");
    let mut session = Session::new(project);
    session.client_connected();
    session.handle(ClientMessage::Viewport {
        width: SLIDE.0,
        height: SLIDE.1,
        dpr: 1.0,
    });
    drain(&mut session);
    session
}

/// Renders the frame the session asks for and acknowledges it, as the browser would.
fn drain(session: &mut Session) {
    while let Some(job) = session.next_render() {
        std::hint::black_box(render_frame(&job));
        session.handle(ClientMessage::FrameAck { seq: job.seq });
    }
    session.take_outbound();
}

fn ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}

use crate::percentile;

fn stats(mut values: Vec<f64>) -> Value {
    values.sort_by(f64::total_cmp);
    json!({
        "count": values.len(),
        "median": percentile(&values, 0.5),
        "p95": percentile(&values, 0.95),
        "max": values.last().copied().unwrap_or(0.0),
    })
}

fn pointer_move(x: f64, y: f64) -> ClientMessage {
    ClientMessage::PointerMove {
        x,
        y,
        snap: false,
        constrain: false,
        alt: false,
    }
}

fn pointer_down(x: f64, y: f64) -> ClientMessage {
    ClientMessage::PointerDown {
        x,
        y,
        tool: Tool::Select,
        extend: false,
        snap: false,
        alt: false,
        image: None,
        tool_session: 0,
    }
}

fn pointer_up(x: f64, y: f64) -> ClientMessage {
    ClientMessage::PointerUp {
        x,
        y,
        snap: false,
        constrain: false,
        alt: false,
    }
}

/// Handling time and feedback time (handling plus the frame it causes) of each step.
#[derive(Default)]
struct Timings {
    handle: Vec<f64>,
    feedback: Vec<f64>,
}

impl Timings {
    fn step(&mut self, session: &mut Session, message: ClientMessage) {
        let start = Instant::now();
        session.handle(message);
        self.handle.push(ms(start));
        drain(session);
        self.feedback.push(ms(start));
    }

    fn report(self) -> Value {
        json!({ "handle_ms": stats(self.handle), "feedback_ms": stats(self.feedback) })
    }
}

fn clicks(session: &mut Session) -> Value {
    let mut timings = Timings::default();
    for i in 0..CLICKS {
        // Alternates between two rectangles so each click changes the selection.
        let (x, y) = if i % 2 == 0 {
            (80.0, 140.0)
        } else {
            (172.0, 188.0)
        };
        let start = Instant::now();
        session.handle(pointer_down(x, y));
        session.handle(pointer_up(x, y));
        timings.handle.push(ms(start));
        drain(session);
        timings.feedback.push(ms(start));
    }
    let mut report = timings.report();
    report["selected"] = json!(session.selection().len());
    report
}

fn drag(session: &mut Session, from: (f64, f64), to: (f64, f64)) -> Value {
    session.handle(pointer_down(from.0, from.1));
    drain(session);
    let mut timings = Timings::default();
    for step in 1..=MOVES {
        let f = step as f64 / MOVES as f64;
        timings.step(
            session,
            pointer_move(from.0 + (to.0 - from.0) * f, from.1 + (to.1 - from.1) * f),
        );
    }
    let start = Instant::now();
    session.handle(pointer_up(to.0, to.1));
    let release = ms(start);
    drain(session);
    let mut report = timings.report();
    report["release_ms"] = json!(release);
    report["committed"] = json!(session.can_undo());
    report["selected"] = json!(session.selection().len());
    // Undo the move so the next scenario starts from the same slide.
    session.handle(ClientMessage::Undo);
    drain(session);
    report
}

fn panel_drag(session: &mut Session) -> Value {
    session.handle(pointer_down(80.0, 140.0));
    session.handle(pointer_up(80.0, 140.0));
    drain(session);
    session.handle(ClientMessage::PanelGestureBegin {
        target: Default::default(),
        targets: vec!["rect1".to_string()],
        member: "x".to_string(),
    });
    drain(session);
    let mut timings = Timings::default();
    for step in 1..=MOVES {
        timings.step(
            session,
            ClientMessage::PanelGestureUpdate {
                value: EditValue::Number(40.0 + step as f64),
            },
        );
    }
    session.handle(ClientMessage::PanelGestureCancel);
    drain(session);
    timings.report()
}

fn playback(session: &mut Session) -> Value {
    session.handle(ClientMessage::Play);
    drain(session);
    let started = Instant::now();
    let mut frames = Vec::new();
    while session.is_playing() && started.elapsed() < Duration::from_millis(PLAY_MS + 500) {
        if let Some(deadline) = session.timeline_deadline() {
            let now = Instant::now();
            if deadline > now {
                std::thread::sleep(deadline - now);
            }
        }
        let start = Instant::now();
        session.timeline_tick(Instant::now());
        drain(session);
        frames.push(ms(start));
    }
    if session.is_playing() {
        session.handle(ClientMessage::Play);
        drain(session);
    }
    json!({ "frame_ms": stats(frames) })
}

/// Runs every scenario and returns the report.
pub fn run(fixtures: &Path) -> Value {
    let dir = tempfile::tempdir().expect("temp folder");
    project(dir.path(), fixtures);
    let mut session = session(dir.path());
    json!({
        "elements": 500,
        "click": clicks(&mut session),
        // From inside rect1 to the right.
        "element_drag": drag(&mut session, (80.0, 140.0), (680.0, 440.0)),
        // From the empty strip right of the grid, across the grid.
        "box_select_drag": drag(&mut session, (1905.0, 118.0), (900.0, 700.0)),
        "panel_drag": panel_drag(&mut session),
        "playback": playback(&mut session),
    })
}

/// The relative change of every median and p95 in `after` against `before`, in percent.
pub fn compare(before: &Value, after: &Value) -> Value {
    fn walk(before: &Value, after: &Value, path: &str, out: &mut serde_json::Map<String, Value>) {
        if let (Some(b), Some(a)) = (before.as_object(), after.as_object()) {
            for (key, a_value) in a {
                let Some(b_value) = b.get(key) else { continue };
                let path = if path.is_empty() {
                    key.clone()
                } else {
                    format!("{path}.{key}")
                };
                if matches!(key.as_str(), "median" | "p95")
                    && let (Some(b), Some(a)) = (b_value.as_f64(), a_value.as_f64())
                {
                    out.insert(
                        path,
                        json!({ "before": b, "after": a,
                                "change_percent": if b > 0.0 { (a - b) / b * 100.0 } else { 0.0 } }),
                    );
                } else {
                    walk(b_value, a_value, &path, out);
                }
            }
        }
    }
    let mut out = serde_json::Map::new();
    walk(before, after, "", &mut out);
    Value::Object(out)
}
