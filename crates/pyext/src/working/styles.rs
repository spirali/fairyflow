//! Styles of the console document (feature 028): what the console reads of elements, styles and
//! constants, and the style actions, each one transaction.

use super::*;
use fairyflow_core::model::ElementKind;
use fairyflow_core::style::{builtin_style_for, is_builtin};
use fairyflow_core::{ConstValue, HeadStyle, Style, StyleProps, edit};

/// A value of the document as JSON.
macro_rules! json_of {
    ($value:expr) => {
        serde_json::to_value($value).map_err(value_error)
    };
}

/// An element as the console reads it, without its children: its fields as the scene file
/// writes them, with `own` holding what is set on it, and the appearance fields of its kind as
/// its style link gives them.
pub(super) fn element_view(element: &Element) -> PyResult<Value> {
    let element = element.without_children();
    let Value::Object(mut view) = serde_json::to_value(&element).map_err(value_error)? else {
        unreachable!("an element is an object");
    };
    for name in fairyflow_core::style::PROPERTIES {
        view.remove(name);
    }
    if !element.has_style() {
        return Ok(Value::Object(view));
    }
    view.insert("own".to_string(), json_of!(element.own())?);
    let mut set = |key: &str, value: Value| {
        if !value.is_null() {
            view.insert(key.to_string(), value);
        }
    };
    match element.kind() {
        ElementKind::Rect(rect) => {
            set("fill", json_of!(&rect.fill())?);
            set("stroke", json_of!(&rect.stroke())?);
            set("corner_radius", json_of!(&rect.corner_radius())?);
        }
        ElementKind::Ellipse(ellipse) => {
            set("fill", json_of!(&ellipse.fill())?);
            set("stroke", json_of!(&ellipse.stroke())?);
        }
        ElementKind::Path(path) => {
            set("fill", json_of!(&path.fill())?);
            set("stroke", json_of!(&path.stroke())?);
            for (key, head) in [
                ("start_head", path.start_head()),
                ("end_head", path.end_head()),
            ] {
                if head.style != HeadStyle::None {
                    set(key, json_of!(&head)?);
                }
            }
        }
        ElementKind::Text(_) | ElementKind::Code(_) => {
            if let Value::Object(words) = json_of!(element.kind().text_style())? {
                for (key, value) in words {
                    set(&key, value);
                }
            }
            if let ElementKind::Code(code) = element.kind() {
                set("theme", code.theme().into());
            }
        }
        ElementKind::Math(math) => {
            set("color", json_of!(&math.style.color)?);
            set("size", json_of!(&math.style.size)?);
        }
        ElementKind::Image(_) | ElementKind::Group(_) | ElementKind::Component(_) => {}
    }
    Ok(Value::Object(view))
}

/// A constant with its type: numbers, bools and text as they are, and any other type named.
fn constant_json(value: &ConstValue) -> Value {
    use serde_json::json;
    match value {
        ConstValue::Number(n) => {
            let whole = n.ten_thousandths();
            if whole % 10_000 == 0 {
                json!(whole / 10_000)
            } else {
                json!(n.to_f64())
            }
        }
        ConstValue::Bool(b) => json!(b),
        ConstValue::Str(s) => json!(s),
        ConstValue::Color(c) => json!({ "color": c.to_string() }),
        ConstValue::Point(x, y) => json!({ "point": [x, y] }),
        ConstValue::Dash(lengths) => json!({ "dash": lengths }),
    }
}

fn style_json(name: &str, style: &Style) -> PyResult<Value> {
    Ok(serde_json::json!({
        "name": name,
        "base": style.base,
        "props": json_of!(&style.props)?,
        "builtin": is_builtin(name),
    }))
}

/// Splits the changes to an element's fields into those of its kind and those of its
/// appearance, which are set on the element itself.
pub(super) fn split_changes(
    changes: Map<String, Value>,
) -> (Map<String, Value>, Map<String, Value>) {
    changes
        .into_iter()
        .partition(|(key, _)| fairyflow_core::style::property_name(key).is_none())
}

impl ConsoleDocument {
    /// Sets appearance properties on an element, from the form scene files write them in.
    pub(super) fn set_own(
        &mut self,
        scene: &str,
        id: &str,
        changes: Map<String, Value>,
    ) -> PyResult<()> {
        let element = self.find(scene, id)?;
        if !element.has_style() {
            return Err(py_error(OpError::PropertyNotOnKind(
                "style".to_string(),
                element.kind().name().to_string(),
            )));
        }
        let mut own: StyleProps = element.own().clone();
        let strokeless = element.kind().stroke().is_none();
        // A color given to an element without a stroke draws one, at the line width.
        let draws_stroke = strokeless
            && changes.contains_key("stroke_color")
            && !changes.contains_key("stroke_width");
        let mut shows_head = false;
        for (member, value) in changes {
            shows_head |= matches!(member.as_str(), "start_head" | "end_head")
                && value.as_str() != Some("none");
            own.set(&member, value).map_err(py_error)?;
        }
        if draws_stroke {
            let width = fairyflow_core::style::line_width(self.working.document().settings());
            own.stroke_width = Some(fairyflow_core::NumberRef::Literal(width));
        }
        // A width set here counts: heads may come with the stroke they need.
        let element = self.find(scene, id)?;
        let no_stroke = element.kind().stroke().is_none()
            && !own
                .stroke_width
                .as_ref()
                .and_then(|w| w.literal())
                .is_some_and(|w| w > fairyflow_core::Coord::ZERO);
        if shows_head && no_stroke {
            return Err(py_error(OpError::HeadsNeedStroke));
        }
        if &own == element.own() {
            return Ok(());
        }
        let style = element.style().map(str::to_string);
        self.apply(Op::SetElementStyle {
            scene: scene_id(scene)?,
            id: element_id(id)?,
            style,
            own,
        })
    }

    /// Refuses a style that a new element names but the project does not have.
    pub(super) fn check_style(&self, name: &str) -> PyResult<()> {
        if is_builtin(name) || self.working.document().settings().style(name).is_some() {
            Ok(())
        } else {
            Err(py_error(OpError::UnknownStyle(name.to_string())))
        }
    }
}

#[pymethods]
impl ConsoleDocument {
    /// The project's background, constants and styles, as JSON. Constants and styles are lists,
    /// in file order, with built-in styles first.
    pub(super) fn project_json(&self) -> PyResult<String> {
        let settings = self.working.document().settings();
        let constants: Vec<Value> = settings
            .constants
            .iter()
            .map(|(name, value)| serde_json::json!([name, constant_json(value)]))
            .collect();
        let (builtin, other): (Vec<_>, Vec<_>) = settings
            .styles
            .iter()
            .partition(|(name, _)| is_builtin(name));
        let styles = builtin
            .into_iter()
            .chain(other)
            .map(|(name, style)| style_json(name, style))
            .collect::<PyResult<Vec<_>>>()?;
        Ok(serde_json::json!({
            "background": settings.background.to_string(),
            "constants": constants,
            "styles": styles,
        })
        .to_string())
    }

    /// The styles a style takes properties from, itself first.
    fn style_chain(&self, name: &str) -> Vec<String> {
        fairyflow_core::style::chain(self.working.document().settings(), name).0
    }

    /// The built-in style of an element's kind, or `None` for an element without a style.
    fn builtin_style(&self, scene: &str, id: &str) -> PyResult<Option<&'static str>> {
        Ok(builtin_style_for(self.find(scene, id)?.kind()))
    }

    /// Gives elements a style, or with `None` the built-in style of their kind.
    #[pyo3(signature = (scene, ids, style=None))]
    fn set_element_style(
        &mut self,
        scene: &str,
        ids: Vec<String>,
        style: Option<&str>,
    ) -> PyResult<()> {
        let scene_value = scene_id(scene)?;
        let ids = element_ids_of(&ids)?;
        let settings = self.working.document().settings();
        let ops = edit::set_element_style(self.scene(&scene_value)?, &ids, style, settings)
            .map_err(py_error)?;
        self.apply_all(ops)
    }

    /// Clears what is set on elements for `members`, or all of it when none are given.
    fn inherit(&mut self, scene: &str, ids: Vec<String>, members: Vec<String>) -> PyResult<()> {
        let scene_value = scene_id(scene)?;
        let ids = element_ids_of(&ids)?;
        let members: Vec<&str> = members.iter().map(String::as_str).collect();
        let ops = edit::inherit(self.scene(&scene_value)?, &ids, &members).map_err(py_error)?;
        self.apply_all(ops)
    }

    /// "New style from selection".
    fn new_style_from(&mut self, scene: &str, id: &str, name: &str) -> PyResult<()> {
        let scene_value = scene_id(scene)?;
        let settings = self.working.document().settings();
        let ops = edit::new_style_from(self.scene(&scene_value)?, &element_id(id)?, name, settings)
            .map_err(py_error)?;
        self.apply_all(ops)
    }

    /// "Update style from selection": the element must use `name`.
    fn update_style_from(&mut self, name: &str, scene: &str, id: &str) -> PyResult<()> {
        let scene_value = scene_id(scene)?;
        let element = self.find(scene, id)?;
        let used = element
            .style()
            .or_else(|| builtin_style_for(element.kind()));
        if let Some(used) = used
            && used != name
        {
            return Err(PyValueError::new_err(format!(
                "update_from: {id} uses style \"{used}\", not \"{name}\""
            )));
        }
        let settings = self.working.document().settings();
        let ops = edit::update_style_from(self.scene(&scene_value)?, &element_id(id)?, settings)
            .map_err(py_error)?;
        self.apply_all(ops)
    }

    /// A new style from `{property: value}` JSON.
    #[pyo3(signature = (name, base, props))]
    fn new_style(&mut self, name: &str, base: Option<&str>, props: &str) -> PyResult<()> {
        let props: Vec<(String, Value)> = parse_object(props)?.into_iter().collect();
        let ops = edit::new_style(self.working.document().settings(), name, base, &props)
            .map_err(py_error)?;
        self.apply_all(ops)
    }

    /// Sets a style's property from a JSON value, or unsets it with no value.
    #[pyo3(signature = (name, member, value=None))]
    fn set_style_prop(&mut self, name: &str, member: &str, value: Option<&str>) -> PyResult<()> {
        let value = value
            .map(serde_json::from_str::<Value>)
            .transpose()
            .map_err(value_error)?;
        let ops = edit::set_style_prop(self.working.document().settings(), name, member, value)
            .map_err(py_error)?;
        self.apply_all(ops)
    }

    #[pyo3(signature = (name, base=None))]
    fn set_style_base(&mut self, name: &str, base: Option<&str>) -> PyResult<()> {
        let ops = edit::set_style_base(self.working.document().settings(), name, base)
            .map_err(py_error)?;
        self.apply_all(ops)
    }

    fn rename_style(&mut self, old: &str, new: &str) -> PyResult<()> {
        let document = self.working.document();
        let ops = edit::rename_style(document.scenes(), document.settings(), old, new)
            .map_err(py_error)?;
        self.apply_all(ops)
    }

    /// Deletes a style, keeping every look, and returns how many elements used it.
    fn delete_style(&mut self, name: &str) -> PyResult<usize> {
        let document = self.working.document();
        let (ops, users) =
            edit::delete_style(document.scenes(), document.settings(), name).map_err(py_error)?;
        self.apply_all(ops)?;
        Ok(users)
    }
}

fn element_ids_of(ids: &[String]) -> PyResult<Vec<ElementId>> {
    ids.iter().map(|id| element_id(id)).collect()
}
