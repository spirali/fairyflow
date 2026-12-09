//! The Python entry point. Runs the server with the GIL released, so the
//! console can run in this same process on its own thread.

mod backend;
mod cache;
mod calls;
mod events;
mod generators;
mod render;
mod terminal;
mod view;
mod working;

use backend::PythonBackend;
use events::EventFeed;
use fairyflow_server::{ForcedExit, RunOptions, logging, run};
use pyo3::exceptions::PyRuntimeError;
use pyo3::prelude::*;
use std::path::PathBuf;

/// Serves `project` until interrupted. Calls `on_ready(url, already_running, pid)` once the
/// editor can be opened. The editor's events go into `events`.
#[pyfunction]
#[pyo3(signature = (project, web_dist, on_ready, events = None))]
fn serve(
    py: Python<'_>,
    project: PathBuf,
    web_dist: PathBuf,
    on_ready: Py<PyAny>,
    events: Option<PyRef<'_, EventFeed>>,
) -> PyResult<()> {
    logging::init();
    let backend = PythonBackend::new(project.clone());
    // Taken before `on_ready`, which is where Python starts to change them.
    let terminal = terminal::Settings::current();
    let before_forced_exit = events
        .as_ref()
        .map(|_| -> ForcedExit { Box::new(move |saved| terminal.restore_and_say_stopped(saved)) });
    // The native player runs in a process of its own, as its windows need a main thread.
    let python: PathBuf = py.import("sys")?.getattr("executable")?.extract()?;
    let player = [
        python.into(),
        "-m".into(),
        "fairyflow".into(),
        "play".into(),
    ];
    let stop = events
        .as_ref()
        .map(|feed| feed.stop_handle())
        .unwrap_or_default();
    let options = RunOptions {
        player: player.to_vec(),
        project,
        web_dist,
        events: events.map(|feed| feed.sink()),
        before_forced_exit,
        stop,
    };
    py.detach(|| {
        run(options, backend, |url, already_running, pid| {
            Python::attach(|py| {
                if let Err(error) = on_ready.call1(py, (url, already_running, pid)) {
                    error.print(py);
                }
            });
        })
    })
    .map_err(|error| PyRuntimeError::new_err(error.to_string()))
}

/// Plays the package at `path` until the author quits (feature 014, R-18). It must be called
/// on the main thread. With `twin`, in a projector and a presenter window; it starts at segment
/// `segment` of scene `scene`, both counted from 1. Raises `ValueError` for a package, scene or
/// segment that cannot be played,
/// before any window opens, and `RuntimeError` if showing the talk fails.
#[pyfunction]
#[pyo3(signature = (path, twin = false, scene = None, segment = None))]
fn play(
    py: Python<'_>,
    path: PathBuf,
    twin: bool,
    scene: Option<i64>,
    segment: Option<i64>,
) -> PyResult<()> {
    logging::init();
    py.detach(|| fairyflow_player::run(&path, twin, scene, segment))
        .map_err(|error| match error.exit_code() {
            2 => pyo3::exceptions::PyValueError::new_err(error.to_string()),
            _ => PyRuntimeError::new_err(error.to_string()),
        })
}

/// Creates a new project in `folder` with a `theme`'s built-in styles: `dark` or `light`.
#[pyfunction]
fn init_project(folder: PathBuf, theme: &str) -> PyResult<()> {
    let theme = match theme {
        "dark" => fairyflow_core::Theme::Dark,
        "light" => fairyflow_core::Theme::Light,
        other => {
            return Err(pyo3::exceptions::PyValueError::new_err(format!(
                "unknown theme {other:?}: use dark or light"
            )));
        }
    };
    fairyflow_project::load::create_project_with(&folder, &fairyflow_core::Settings::themed(theme))
        .map_err(|error| PyRuntimeError::new_err(error.to_string()))
}

/// The project's code files as `(relative path, absolute path)`, sorted (feature 029).
#[pyfunction]
fn project_code_files(root: PathBuf) -> Vec<(String, PathBuf)> {
    fairyflow_project::code::project_code_files(&root)
        .into_iter()
        .map(|file| (file.path, file.absolute))
        .collect()
}

/// The project-relative path of `path` when it is one of the project's code files.
#[pyfunction]
fn code_path(root: PathBuf, path: PathBuf) -> Option<String> {
    fairyflow_project::code::code_path(&root, &path)
}

/// Whether `path` is one of the project's code files, which a file that no longer exists is if
/// it would have been.
#[pyfunction]
fn is_project_code(root: PathBuf, path: PathBuf) -> bool {
    fairyflow_project::code::is_project_code(&root, &path)
}

/// Whether the document accepts `text` as a color.
#[pyfunction]
/// Whether `text` is a CSS color. Project color names are checked against the project's colors
/// by the console (feature 015).
fn is_css_color(text: &str) -> bool {
    fairyflow_core::Color::parse(text).is_ok()
}

/// A CSS color as the document stores it (`#rrggbbaa`), or `text` unchanged when it is not one,
/// such as a constant's name. Lets console values compare colors by what they are.
#[pyfunction]
fn stored_color(text: &str) -> String {
    fairyflow_core::Color::parse(text).map_or_else(|_| text.to_string(), |c| c.to_string())
}

fn refusal(error: fairyflow_core::OpError) -> PyErr {
    pyo3::exceptions::PyValueError::new_err(error.to_string())
}

/// The member names a refusal can carry, as the core's errors hold them.
fn member_name(member: &str) -> PyResult<&'static str> {
    [
        "size",
        "font",
        "theme",
        "color",
        "weight",
        "w",
        "h",
        "start_head",
        "end_head",
        "italic",
        "language",
    ]
    .into_iter()
    .find(|m| *m == member)
    .ok_or_else(|| pyo3::exceptions::PyValueError::new_err(format!("unknown member {member}")))
}

/// Checks a font weight; raises the core's message (feature 024, FR-011).
#[pyfunction]
fn check_weight(weight: f64) -> PyResult<u16> {
    fairyflow_core::check_weight(weight).map_err(refusal)
}

/// Checks a head style name for the member `start_head` or `end_head`.
#[pyfunction]
fn parse_head_style(member: &str, name: &str) -> PyResult<&'static str> {
    fairyflow_core::HeadStyle::parse(member_name(member)?, name)
        .map(fairyflow_core::HeadStyle::name)
        .map_err(refusal)
}

/// Raises the core's refusal of a missing value for a text or code style member.
#[pyfunction]
fn missing_value(member: &str) -> PyResult<()> {
    Err(refusal(fairyflow_core::OpError::missing_value(
        member_name(member)?,
    )))
}

/// Raises the core's refusal of an automatic size for `member` (`w` or `h`) of a kind.
#[pyfunction]
fn automatic_size(member: &str, kind: &str) -> PyResult<()> {
    Err(refusal(fairyflow_core::OpError::automatic_size(
        member_name(member)?,
        kind,
    )))
}

/// The member table (feature 024): one dict per member with `name`, `keyable`, `bindable`,
/// `step`, `kinds` and `automatic` (the kinds that may leave it automatic).
#[pyfunction]
fn members(py: Python<'_>) -> PyResult<Vec<Py<PyAny>>> {
    use pyo3::types::PyDict;
    fairyflow_core::member::MEMBERS
        .iter()
        .map(|member| {
            let item = PyDict::new(py);
            item.set_item("name", member.name)?;
            item.set_item("keyable", member.property.is_some())?;
            item.set_item("bindable", member.bindable)?;
            item.set_item("step", member.step)?;
            item.set_item("kinds", member.kinds.names())?;
            item.set_item("automatic", member.automatic.names())?;
            Ok(item.into_any().unbind())
        })
        .collect()
}

/// What the author calls an element given its JSON: a group with a direction is a row or a
/// column (feature 024).
#[pyfunction]
fn shown_name(element_json: &str) -> PyResult<&'static str> {
    let kind: fairyflow_core::ElementKind = serde_json::from_str(element_json)
        .map_err(|error| pyo3::exceptions::PyValueError::new_err(error.to_string()))?;
    Ok(kind.shown_name())
}

/// A built-in expression function on plain values, as expressions compute it (feature 024):
/// numbers, `(x, y)` points, colors as text, and text. Errors are the expression's own.
#[pyfunction]
fn call_builtin(py: Python<'_>, name: &str, args: Vec<Bound<'_, PyAny>>) -> PyResult<Py<PyAny>> {
    use fairyflow_core::expr::EvalValue;
    use pyo3::types::{PyBool, PyFloat, PyInt, PyString};
    let value = |arg: &Bound<'_, PyAny>| -> PyResult<EvalValue> {
        if arg.is_instance_of::<PyBool>() {
            return Ok(EvalValue::Bool(arg.extract()?));
        }
        if arg.is_instance_of::<PyInt>() || arg.is_instance_of::<PyFloat>() {
            return Ok(EvalValue::Number(arg.extract()?));
        }
        if arg.is_instance_of::<PyString>() {
            let text: String = arg.extract()?;
            return Ok(match fairyflow_core::Color::parse(&text) {
                Ok(color) => EvalValue::Color(color),
                Err(_) => EvalValue::Str(text),
            });
        }
        let (x, y): (f64, f64) = arg
            .extract()
            .or_else(|_| {
                Ok::<_, PyErr>((arg.getattr("x")?.extract()?, arg.getattr("y")?.extract()?))
            })
            .map_err(|_: PyErr| {
                pyo3::exceptions::PyTypeError::new_err(format!(
                    "`{name}` cannot take {}",
                    arg.get_type()
                        .name()
                        .map(|n| n.to_string())
                        .unwrap_or_default()
                ))
            })?;
        Ok(EvalValue::Point(x, y))
    };
    let args = args.iter().map(value).collect::<PyResult<Vec<_>>>()?;
    let result = fairyflow_core::expr::interp::call_builtin(name, &args)
        .map_err(|problem| pyo3::exceptions::PyValueError::new_err(problem.to_string()))?;
    Ok(match result {
        EvalValue::Number(n) => n.into_pyobject(py)?.into_any().unbind(),
        EvalValue::Point(x, y) => (x, y).into_pyobject(py)?.into_any().unbind(),
        EvalValue::Color(color) => color.to_string().into_pyobject(py)?.into_any().unbind(),
        EvalValue::Str(text) => text.into_pyobject(py)?.into_any().unbind(),
        EvalValue::Bool(b) => pyo3::types::PyBool::new(py, b)
            .to_owned()
            .into_any()
            .unbind(),
        other => {
            return Err(pyo3::exceptions::PyTypeError::new_err(format!(
                "`{name}` gave a {} the console cannot hold",
                other.type_name()
            )));
        }
    })
}

#[pymodule]
fn _native(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add("VERSION", env!("CARGO_PKG_VERSION"))?;
    module.add(
        "BUILTIN_FUNCTIONS",
        fairyflow_core::expr::parser::FUNCTIONS.to_vec(),
    )?;
    module.add(
        "HEAD_STYLES",
        fairyflow_core::HeadStyle::ALL
            .map(fairyflow_core::HeadStyle::name)
            .to_vec(),
    )?;
    module.add(
        "DEFAULT_HEAD_SIZE",
        fairyflow_core::path_end::DEFAULT_HEAD_SIZE.to_f64(),
    )?;
    module.add_class::<working::ConsoleDocument>()?;
    module.add_class::<EventFeed>()?;
    module.add(
        "ExportError",
        module.py().get_type::<working::ExportError>(),
    )?;
    module.add_function(wrap_pyfunction!(check_weight, module)?)?;
    module.add_function(wrap_pyfunction!(parse_head_style, module)?)?;
    module.add_function(wrap_pyfunction!(missing_value, module)?)?;
    module.add_function(wrap_pyfunction!(automatic_size, module)?)?;
    module.add_function(wrap_pyfunction!(render::render_moments, module)?)?;
    module.add_function(wrap_pyfunction!(is_css_color, module)?)?;
    module.add_function(wrap_pyfunction!(stored_color, module)?)?;
    module.add_function(wrap_pyfunction!(call_builtin, module)?)?;
    module.add_function(wrap_pyfunction!(shown_name, module)?)?;
    module.add_function(wrap_pyfunction!(members, module)?)?;
    module.add_function(wrap_pyfunction!(init_project, module)?)?;
    module.add_function(wrap_pyfunction!(project_code_files, module)?)?;
    module.add_function(wrap_pyfunction!(code_path, module)?)?;
    module.add_function(wrap_pyfunction!(is_project_code, module)?)?;
    module.add_function(wrap_pyfunction!(play, module)?)?;
    module.add_function(wrap_pyfunction!(serve, module)?)
}
