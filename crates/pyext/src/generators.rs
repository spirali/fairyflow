//! `PyGenerators`: the component generators registered from Python, as the host of
//! `fairyflow_core::component::Generators` (feature 023). With `PyCalls`, the only place where the
//! editor meets Python.
//!
//! A generator runs against a scratch console document: an empty scene with the project's
//! settings and the shared render context, so it can build anything the console builds and
//! measure text with the project's fonts. The result is validated and memoized by (name,
//! generation, exact input bits).

use crate::working::ConsoleDocument;
use fairyflow_core::component::{GenerateError, Generators, Inputs, Output, ParamArg, ParamSpec};
use fairyflow_core::model::{Param, ParamType, ParamValue, VarValue};
use fairyflow_core::{
    Coord, Document, Element, ElementKind, IdAllocator, Port, PortAt, Scene, SceneId, Segment,
    SegmentId, Value,
};
use fairyflow_server::components::GenerateEnv;
use pyo3::prelude::*;
use serde_json::json;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

/// Results kept per generator.
const MEMO_ENTRIES: usize = 256;

#[derive(Default)]
struct Memo {
    entries: HashMap<String, VecDeque<(String, Output)>>,
}

impl Memo {
    fn get(&mut self, name: &str, key: &str) -> Option<Output> {
        let list = self.entries.get_mut(name)?;
        let at = list.iter().position(|(k, _)| k == key)?;
        let entry = list.remove(at)?;
        let output = entry.1.clone();
        list.push_back(entry);
        Some(output)
    }

    fn put(&mut self, name: &str, key: String, output: Output) {
        let list = self.entries.entry(name.to_string()).or_default();
        list.push_back((key, output));
        while list.len() > MEMO_ENTRIES {
            list.pop_front();
        }
    }

    fn clear(&mut self, name: &str) {
        self.entries.remove(name);
    }
}

#[derive(Default)]
pub struct PyGenerators {
    /// The Python component `Registry`, set when the console starts.
    registry: OnceLock<Py<PyAny>>,
    /// The console `Runtime`, which runs generators.
    runtime: OnceLock<Py<PyAny>>,
    /// Bumped by the registry whenever a generator is added, replaced or removed.
    changes: Arc<AtomicU64>,
    memo: Arc<Mutex<Memo>>,
    /// The registered names, copied on every change. The session reads them for each state it
    /// publishes, so that must not wait for the interpreter lock: an abandoned command can
    /// hold it for as long as it runs.
    names: Arc<Mutex<Vec<String>>>,
    /// The generation of every name the registry has seen, copied on every change, for the
    /// same reason.
    generations: Arc<Mutex<HashMap<String, u64>>>,
    /// Each registered generator's signature and source as the registry's JSON, copied on every
    /// change.
    signatures: Arc<Mutex<HashMap<String, String>>>,
}

impl PyGenerators {
    /// Connects the registry and the runtime, and asks the registry to tell us about changes.
    pub fn connect(&self, registry: Bound<'_, PyAny>, runtime: Bound<'_, PyAny>) -> PyResult<()> {
        let changes = Arc::clone(&self.changes);
        let memo = Arc::clone(&self.memo);
        let names = Arc::clone(&self.names);
        let generations = Arc::clone(&self.generations);
        let signatures = Arc::clone(&self.signatures);
        let source = registry.clone().unbind();
        let notify =
            pyo3::types::PyCFunction::new_closure(registry.py(), None, None, move |args, _| {
                let source = source.bind(args.py());
                if let Ok(name) = args.get_item(0).and_then(|n| n.extract::<String>()) {
                    memo.lock().unwrap().clear(&name);
                    let generation = registry_generation(source, &name)?;
                    match registry_signature(source, &name)? {
                        Some(text) => signatures.lock().unwrap().insert(name.clone(), text),
                        None => signatures.lock().unwrap().remove(&name),
                    };
                    generations.lock().unwrap().insert(name, generation);
                }
                let current = registered_names(source)?;
                *names.lock().unwrap() = current;
                changes.fetch_add(1, Ordering::SeqCst);
                PyResult::Ok(())
            })?;
        registry.setattr("on_change", notify)?;
        let current = registered_names(&registry)?;
        {
            let mut generations = self.generations.lock().unwrap();
            let mut signatures = self.signatures.lock().unwrap();
            for name in &current {
                generations.insert(name.clone(), registry_generation(&registry, name)?);
                if let Some(text) = registry_signature(&registry, name)? {
                    signatures.insert(name.clone(), text);
                }
            }
        }
        *self.names.lock().unwrap() = current;
        let _ = self.registry.set(registry.unbind());
        let _ = self.runtime.set(runtime.unbind());
        Ok(())
    }
}

fn registered_names(registry: &Bound<'_, PyAny>) -> PyResult<Vec<String>> {
    registry.call_method0("names")?.extract()
}

fn registry_signature(registry: &Bound<'_, PyAny>, name: &str) -> PyResult<Option<String>> {
    registry.call_method1("signature_json", (name,))?.extract()
}

fn registry_generation(registry: &Bound<'_, PyAny>, name: &str) -> PyResult<u64> {
    registry.call_method1("generation", (name,))?.extract()
}

fn error(name: &str, message: impl Into<String>) -> GenerateError {
    GenerateError {
        generator: name.to_string(),
        message: message.into(),
        file: None,
        line: None,
    }
}

fn coord(value: f64) -> Option<Coord> {
    Coord::from_f64(value).ok()
}

/// The key a result is remembered under: every input to the bit.
fn memo_key(inputs: &Inputs) -> String {
    let mut key = format!("{:x}/{:x}", inputs.w.to_bits(), inputs.h.to_bits());
    for (name, arg) in &inputs.params {
        key.push_str(&format!("|{name}={arg:?}"));
    }
    key
}

fn args_json(inputs: &Inputs) -> serde_json::Value {
    let mut object = serde_json::Map::new();
    for (name, arg) in &inputs.params {
        let value = match arg {
            ParamArg::Scalar(value) => serde_json::to_value(value),
            ParamArg::List(values) => serde_json::to_value(values),
        };
        object.insert(name.clone(), value.unwrap_or(serde_json::Value::Null));
    }
    serde_json::Value::Object(object)
}

/// The path of names from the output's top level to the element `id`.
fn name_path(children: &[Element], id: fairyflow_core::ElementId) -> Option<Vec<String>> {
    for child in children {
        if *child.id() == id {
            return Some(vec![child.label().to_string()]);
        }
        if let Some(mut rest) = name_path(child.children(), id) {
            rest.insert(0, child.label().to_string());
            return Some(rest);
        }
    }
    None
}

fn parse_anchor(text: &str) -> Option<fairyflow_core::Anchor> {
    serde_json::from_value(serde_json::Value::String(text.to_string())).ok()
}

impl PyGenerators {
    /// What the registry said of `name` at its last change. Read from the copy: the session
    /// asks between events, without the interpreter lock.
    fn copied(&self, name: &str) -> Option<serde_json::Value> {
        let text: Option<String> = self.signatures.lock().unwrap().get(name).cloned();
        serde_json::from_str(&text?).ok()
    }

    fn run(&self, name: &str, inputs: &Inputs, env: &GenerateEnv) -> Result<Output, GenerateError> {
        let runtime = self
            .runtime
            .get()
            .ok_or_else(|| error(name, "not registered"))?;
        let scene_id = SceneId::parse("scratch").expect("a valid scene ID");
        let scene = Scene::new(scene_id.clone(), "scratch".to_string(), Vec::new())
            .with_segments(vec![Segment::new(SegmentId::new(1), None)]);
        let document = Document::new(env.settings.clone(), vec![scene])
            .map_err(|e| error(name, e.to_string()))?;
        Python::attach(|py| {
            let scratch = Bound::new(
                py,
                ConsoleDocument::new(
                    Arc::new(document),
                    IdAllocator::default(),
                    scene_id.clone(),
                    Vec::new(),
                    env.context.clone(),
                    (0, 0.0),
                    false,
                ),
            )
            .map_err(|e| error(name, e.to_string()))?;
            let text: String = runtime
                .bind(py)
                .call_method1(
                    "generate_json",
                    (
                        name,
                        args_json(inputs).to_string(),
                        inputs.w,
                        inputs.h,
                        &scratch,
                    ),
                )
                .and_then(|r| r.extract())
                .map_err(|e| error(name, e.to_string()))?;
            let result: serde_json::Value =
                serde_json::from_str(&text).map_err(|e| error(name, e.to_string()))?;
            if let Some(message) = result.get("error").and_then(|m| m.as_str()) {
                return Err(GenerateError {
                    generator: name.to_string(),
                    message: message.to_string(),
                    file: result
                        .get("file")
                        .and_then(|f| f.as_str())
                        .map(String::from),
                    line: result
                        .get("line")
                        .and_then(|l| l.as_u64())
                        .map(|l| l as u32),
                });
            }
            let added: Vec<String> = result["added"]
                .as_array()
                .map(|ids| {
                    ids.iter()
                        .filter_map(|id| id.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default();
            let children = scratch
                .borrow()
                .top_level(&scene_id, &added)
                .map_err(|m| error(name, m))?
                .into_iter()
                .map(Element::named_by_id)
                .collect::<Vec<_>>();
            let mut ports = Vec::new();
            for port in result["ports"].as_array().into_iter().flatten() {
                let port_name = port["name"].as_str().unwrap_or_default().to_string();
                let at = if let Some(at) = port["at"].as_array() {
                    let x = at.first().and_then(|v| v.as_f64()).and_then(coord);
                    let y = at.get(1).and_then(|v| v.as_f64()).and_then(coord);
                    match (x, y) {
                        (Some(x), Some(y)) => PortAt::Point { at: (x, y) },
                        _ => {
                            return Err(error(
                                name,
                                format!("port {port_name} has no usable point"),
                            ));
                        }
                    }
                } else {
                    let child = port["child"].as_str().unwrap_or_default();
                    let path = fairyflow_core::ElementId::parse(child)
                        .ok()
                        .and_then(|id| name_path(&children, id))
                        .ok_or_else(|| {
                        error(
                            name,
                            format!(
                                "port {port_name} names an element that was not added with c.add()"
                            ),
                        )
                    })?;
                    let anchor = parse_anchor(port["anchor"].as_str().unwrap_or("center"))
                        .ok_or_else(|| error(name, format!("port {port_name}: unknown anchor")))?;
                    PortAt::Anchor {
                        child: path,
                        anchor,
                    }
                };
                ports.push(Port {
                    name: port_name,
                    at,
                });
            }
            validate(name, &children, &ports)?;
            let values = output_values(name, &result["outputs"])?;
            Ok(Output {
                children,
                ports,
                values,
            })
        })
    }
}

/// The values `c.output()` reported, sorted by name. A value of another type is refused.
fn output_values(
    name: &str,
    reported: &serde_json::Value,
) -> Result<Vec<fairyflow_core::OutputValue>, GenerateError> {
    use fairyflow_core::{ColorRef, OutputValue, Ratio, Value};
    let mut values = Vec::new();
    for entry in reported.as_array().into_iter().flatten() {
        let output = entry["name"].as_str().unwrap_or_default().to_string();
        let value = if let Some(n) = entry.get("number").and_then(|v| v.as_f64()) {
            Ratio::from_f64(n)
                .map(Value::Number)
                .map_err(|_| error(name, format!("output {output} is out of range")))?
        } else if let Some(b) = entry.get("bool").and_then(|v| v.as_bool()) {
            Value::Bool(b)
        } else if let Some(text) = entry.get("string").and_then(|v| v.as_str()) {
            Value::Str(text.to_string())
        } else if let Some(text) = entry.get("color").and_then(|v| v.as_str()) {
            let color: ColorRef = serde_json::from_value(serde_json::json!(text))
                .map_err(|_| error(name, format!("output {output} is not a color")))?;
            Value::Color(color)
        } else {
            return Err(error(
                name,
                format!("output {output} must be a number, bool, string or color"),
            ));
        };
        values.push(OutputValue::new(output, value));
    }
    values.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(values)
}

/// The output must be something a component can hold: names unique, no component inside, and
/// expressions that stay inside.
fn validate(name: &str, children: &[Element], ports: &[Port]) -> Result<(), GenerateError> {
    let mut component =
        fairyflow_core::model::Component::new(name, Coord::from_pixels(1), Coord::from_pixels(1));
    component.ports = ports.to_vec();
    let element = Element::new(
        fairyflow_core::ElementId::new("component", 1),
        fairyflow_core::Placement::origin(),
        ElementKind::Component(component),
    )
    .with_name("generated")
    .with_children(children.to_vec());
    let scene = Scene::new(
        SceneId::parse("scratch").expect("a valid scene ID"),
        "scratch".to_string(),
        vec![element],
    )
    .with_segments(vec![Segment::new(SegmentId::new(1), None)]);
    scene.validate().map_err(|e| error(name, e.to_string()))
}

impl Generators for PyGenerators {
    /// From the copy of the names: the session asks this between events, and must not wait for
    /// the interpreter lock.
    fn has(&self, name: &str) -> bool {
        self.names.lock().unwrap().iter().any(|n| n == name)
    }

    fn signature(&self, name: &str) -> Option<Vec<ParamSpec>> {
        // From the copy: the panel asks between events, without the interpreter lock.
        let mut copied = self.copied(name)?;
        let list: Vec<serde_json::Value> = serde_json::from_value(copied["params"].take()).ok()?;
        list.into_iter()
            .map(|entry| {
                let param_name = entry["name"].as_str()?.to_string();
                let type_text = entry["type"].as_str()?;
                let ty: ParamType = match type_text.strip_prefix("list:") {
                    Some(item) => serde_json::from_value(json!({ "list": item })).ok()?,
                    None => serde_json::from_value(json!(type_text)).ok()?,
                };
                let default = match ty {
                    ParamType::List(item) => {
                        let values = entry["default"]
                            .as_array()?
                            .iter()
                            .map(|v| item.value_from_json(v.clone()).ok())
                            .collect::<Option<Vec<Value>>>()?;
                        ParamValue::List(values)
                    }
                    scalar => ParamValue::Scalar(VarValue::Const(
                        scalar
                            .scalar()?
                            .value_from_json(entry["default"].clone())
                            .ok()?,
                    )),
                };
                let range = entry["range"]
                    .as_array()
                    .and_then(|r| Some((r.first()?.as_f64()?, r.get(1)?.as_f64()?)));
                let choices: Vec<String> = entry["choices"]
                    .as_array()
                    .map(|c| {
                        c.iter()
                            .filter_map(|v| v.as_str().map(str::to_string))
                            .collect()
                    })
                    .unwrap_or_default();
                Some(ParamSpec {
                    name: param_name.clone(),
                    ty,
                    default: Param {
                        name: param_name,
                        ty,
                        value: default,
                        choices,
                        carry: None,
                    },
                    range,
                })
            })
            .collect()
    }

    fn source(&self, name: &str) -> Option<(String, u32)> {
        let copied = self.copied(name)?;
        let source = copied.get("source")?;
        let file = source.get("file")?.as_str()?.to_string();
        let line = u32::try_from(source.get("line")?.as_u64()?).ok()?;
        Some((file, line))
    }

    fn generate(
        &self,
        name: &str,
        inputs: &Inputs,
        env: &dyn std::any::Any,
    ) -> Result<Output, GenerateError> {
        let env = env
            .downcast_ref::<GenerateEnv>()
            .ok_or_else(|| error(name, "the editor gave no environment"))?;
        let key = memo_key(inputs);
        if let Some(found) = self.memo.lock().unwrap().get(name, &key) {
            return Ok(found);
        }
        let generation = self.generation(name);
        let output = self.run(name, inputs, env)?;
        if self.generation(name) == generation {
            self.memo.lock().unwrap().put(name, key, output.clone());
        }
        Ok(output)
    }

    fn generate_fresh(
        &self,
        name: &str,
        inputs: &Inputs,
        env: &dyn std::any::Any,
    ) -> Result<Output, GenerateError> {
        let env = env
            .downcast_ref::<GenerateEnv>()
            .ok_or_else(|| error(name, "the editor gave no environment"))?;
        self.run(name, inputs, env)
    }

    fn changes(&self) -> u64 {
        self.changes.load(Ordering::SeqCst)
    }

    fn names(&self) -> Vec<String> {
        self.names.lock().unwrap().clone()
    }

    fn generation(&self, name: &str) -> u64 {
        self.generations
            .lock()
            .unwrap()
            .get(name)
            .copied()
            .unwrap_or(0)
    }
}
