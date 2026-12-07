//! Keys and bindings of a component's parameters (feature 023, T057). A parameter keys and
//! binds like a variable; the regeneration over time happens when the command is committed.

use super::*;
use fairyflow_core::model::ParamValue;

impl ConsoleDocument {
    /// The component `id` of `scene` and its parameter `name`, which must be a scalar.
    fn scalar_param(
        &self,
        scene: &SceneId,
        id: &ElementId,
        name: &str,
    ) -> PyResult<(fairyflow_core::Component, usize, fairyflow_core::VarType)> {
        let element = self
            .scene(scene)?
            .element(id)
            .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))?;
        let ElementKind::Component(component) = element.kind() else {
            return Err(PyValueError::new_err(format!("{id} is not a component")));
        };
        let index = component
            .params
            .iter()
            .position(|p| p.name == name)
            .ok_or_else(|| {
                PyLookupError::new_err(format!("{} has no parameter {name:?}", component.generator))
            })?;
        let ty = component.params[index].ty.scalar().ok_or_else(|| {
            pyo3::exceptions::PyTypeError::new_err(
                "list parameters are set as a whole, not keyed or bound",
            )
        })?;
        Ok((component.clone(), index, ty))
    }

    fn set_param_value(
        &mut self,
        scene: SceneId,
        id: ElementId,
        mut component: fairyflow_core::Component,
        index: usize,
        value: fairyflow_core::VarValue,
    ) -> PyResult<()> {
        component.params[index].value = ParamValue::Scalar(value);
        self.apply(Op::SetElementKind {
            scene,
            id,
            kind: ElementKind::Component(component),
        })
    }
}

#[pymethods]
impl ConsoleDocument {
    /// Keys parameter `name` of component `id` at the playhead, or at `ms` into segment
    /// `segment` (0-based). A constant parameter keeps its value as the first key.
    #[pyo3(signature = (scene, id, name, value, ease, segment=None, ms=None))]
    #[allow(clippy::too_many_arguments)]
    fn key_param(
        &mut self,
        scene: &str,
        id: &str,
        name: &str,
        value: &str,
        ease: &str,
        segment: Option<usize>,
        ms: Option<f64>,
    ) -> PyResult<()> {
        let (scene_value, id_value) = (scene_id(scene)?, element_id(id)?);
        let (component, index, ty) = self.scalar_param(&scene_value, &id_value, name)?;
        let json: serde_json::Value = serde_json::from_str(value).map_err(value_error)?;
        let value = ty.value_from_json(json).map_err(PyValueError::new_err)?;
        let target = self.scene(&scene_value)?;
        let (playhead_segment, playhead_ms) = self.at_for(&scene_value);
        let at_index = segment.unwrap_or(playhead_segment);
        let seg = *target
            .segments()
            .get(at_index)
            .ok_or_else(|| PyValueError::new_err("that segment does not exist"))?
            .id();
        let at = fairyflow_core::timeline::round_to_frame(ms.unwrap_or(playhead_ms));
        let ParamValue::Scalar(current) = &component.params[index].value else {
            unreachable!("a scalar parameter");
        };
        let mut keys = match current {
            fairyflow_core::VarValue::Keys(keys) => keys.clone(),
            fairyflow_core::VarValue::Const(old) => vec![Key {
                seg: *target.segments()[0].id(),
                at: 0,
                v: old.clone(),
                ease: Ease::Linear,
            }],
            fairyflow_core::VarValue::Expr(_) => {
                return Err(PyValueError::new_err(format!(
                    "{}.params.{name} is bound to an expression; unbind it first",
                    component.generator
                )));
            }
        };
        keys.retain(|k| !(k.seg == seg && k.at == at));
        keys.push(Key {
            seg,
            at,
            v: value,
            ease: easing(ease)?,
        });
        keys.sort_by_key(|k| (target.segment_index(&k.seg).unwrap_or(0), k.at));
        self.set_param_value(
            scene_value,
            id_value,
            component,
            index,
            fairyflow_core::VarValue::Keys(keys),
        )
    }

    /// Gives scalar parameter `name` of component `id` the JSON `value` at the playhead, as an
    /// assignment to a property: with record on, or when it has keys, it is keyed under the
    /// editing rules, and the playhead moves to the end of a segment that grew. Returns whether
    /// it was keyed; when not, nothing changed and the value is set as a constant instead.
    fn edit_param(&mut self, scene: &str, id: &str, name: &str, value: &str) -> PyResult<bool> {
        let (scene_value, id_value) = (scene_id(scene)?, element_id(id)?);
        let (component, index, ty) = self.scalar_param(&scene_value, &id_value, name)?;
        let json: serde_json::Value = serde_json::from_str(value).map_err(value_error)?;
        let value = ty.value_from_json(json).map_err(PyValueError::new_err)?;
        let ParamValue::Scalar(current) = &component.params[index].value else {
            unreachable!("a scalar parameter");
        };
        let mut context = self.edit_context(None);
        context.playhead = self.at_for(&scene_value);
        let (keys, moved) = fairyflow_core::timeline::edit_var_keys(
            self.scene(&scene_value)?,
            current,
            &value,
            context,
        );
        let Some(keys) = keys else {
            return Ok(false);
        };
        self.set_param_value(
            scene_value.clone(),
            id_value,
            component,
            index,
            fairyflow_core::VarValue::Keys(keys),
        )?;
        if let Some(ms) = moved.filter(|_| scene_value == self.current) {
            self.playhead.1 = f64::from(ms);
            self.evaluated.lock().unwrap().clear();
        }
        Ok(true)
    }

    /// Binds parameter `name` of component `id` to expression text, read from outside the
    /// component. Its fallback is the value the parameter has now.
    fn bind_param(&mut self, scene: &str, id: &str, name: &str, text: &str) -> PyResult<()> {
        let (scene_value, id_value) = (scene_id(scene)?, element_id(id)?);
        let (component, index, ty) = self.scalar_param(&scene_value, &id_value, name)?;
        let target = self.scene(&scene_value)?;
        let parent = target
            .locate(&id_value)
            .and_then(|(parent, _)| parent.map(|p| *p.id()));
        let expr = fairyflow_core::expr::scope::check_variable_with_functions(
            target,
            self.working.document().settings(),
            parent.as_ref(),
            ty,
            text,
            &|name| self.calls.has(name),
        )
        .map_err(|e| check_error(text, e))?;
        let ParamValue::Scalar(current) = &component.params[index].value else {
            unreachable!("a scalar parameter");
        };
        let fallback = match current {
            fairyflow_core::VarValue::Const(value) => Some(value.clone()),
            fairyflow_core::VarValue::Keys(keys) => keys.first().map(|k| k.v.clone()),
            fairyflow_core::VarValue::Expr(old) => Some(old.fallback().clone()),
        };
        let expr = match fallback {
            Some(value) => expr.with_fallback(value),
            None => expr,
        };
        self.set_param_value(
            scene_value,
            id_value,
            component,
            index,
            fairyflow_core::VarValue::Expr(expr),
        )
    }

    /// Sets the carry of parameter `name` of component `id` to the expression `text`, or removes
    /// it when `text` is none. The parameter's own value and keys stay.
    fn set_param_carry(
        &mut self,
        scene: &str,
        id: &str,
        name: &str,
        text: Option<&str>,
    ) -> PyResult<()> {
        let (scene_value, id_value) = (scene_id(scene)?, element_id(id)?);
        let (mut component, index, ty) = self.scalar_param(&scene_value, &id_value, name)?;
        component.params[index].carry = match text {
            None => None,
            Some(text) => {
                let target = self.scene(&scene_value)?;
                let parent = target
                    .locate(&id_value)
                    .and_then(|(parent, _)| parent.map(|p| *p.id()));
                let expr = fairyflow_core::expr::scope::check_variable_with_functions(
                    target,
                    self.working.document().settings(),
                    parent.as_ref(),
                    ty,
                    text,
                    &|name| self.calls.has(name),
                )
                .map_err(|e| check_error(text, e))?;
                Some(expr.with_fallback(ty.zero()))
            }
        };
        self.apply(Op::SetElementKind {
            scene: scene_value,
            id: id_value,
            kind: ElementKind::Component(component),
        })
    }

    /// How parameter `name` of component `id` is defined: `const`, `keys` or `expr`, with the
    /// key count or the expression text.
    fn param_definition(&self, scene: &str, id: &str, name: &str) -> PyResult<(String, String)> {
        let (scene_value, id_value) = (scene_id(scene)?, element_id(id)?);
        let element = self
            .scene(&scene_value)?
            .element(&id_value)
            .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))?;
        let ElementKind::Component(component) = element.kind() else {
            return Err(PyValueError::new_err(format!("{id} is not a component")));
        };
        let param = component
            .param(name)
            .ok_or_else(|| PyLookupError::new_err(format!("no parameter {name:?}")))?;
        Ok(match &param.value {
            ParamValue::List(values) => ("const".into(), values.len().to_string()),
            ParamValue::Scalar(fairyflow_core::VarValue::Const(_)) => {
                ("const".into(), String::new())
            }
            ParamValue::Scalar(fairyflow_core::VarValue::Keys(keys)) => {
                ("keys".into(), keys.len().to_string())
            }
            ParamValue::Scalar(fairyflow_core::VarValue::Expr(expr)) => {
                ("expr".into(), expr.text().to_string())
            }
        })
    }

    /// The value parameter `name` of component `id` has at the playhead, as JSON: keys and
    /// expressions are evaluated.
    fn param_value(&self, scene: &str, id: &str, name: &str) -> PyResult<String> {
        let (scene_value, id_value) = (scene_id(scene)?, element_id(id)?);
        let target = self.scene(&scene_value)?;
        let (segment, ms) = self.at_for(&scene_value);
        let inputs = fairyflow_core::eval::component_inputs(
            target,
            self.working.document().settings(),
            segment,
            ms,
            &*self.context,
            &*self.calls,
            &self.working.document().place_for(target),
            &id_value,
        )
        .ok_or_else(|| PyValueError::new_err(format!("{id} is not a component")))?;
        let (_, arg) = inputs
            .params
            .iter()
            .find(|(n, _)| n == name)
            .ok_or_else(|| PyLookupError::new_err(format!("no parameter {name:?}")))?;
        let json = match arg {
            fairyflow_core::component::ParamArg::Scalar(value) => serde_json::to_string(value),
            fairyflow_core::component::ParamArg::List(values) => serde_json::to_string(values),
        };
        json.map_err(value_error)
    }

    /// The values the generator reported for component `id` at the playhead, as a JSON object
    /// in name order.
    fn outputs_at(&self, scene: &str, id: &str) -> PyResult<String> {
        let (scene_value, id_value) = (scene_id(scene)?, element_id(id)?);
        let target = self.scene(&scene_value)?;
        let (segment, ms) = self.at_for(&scene_value);
        let element = target
            .element(&id_value)
            .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))?;
        let ElementKind::Component(component) = element.kind() else {
            return Err(PyValueError::new_err(format!("{id} is not a component")));
        };
        let values = match fairyflow_core::component::materialize_output(element, segment, ms) {
            Some(output) => output.into_owned().values,
            None => component.outputs.clone(),
        };
        let json =
            fairyflow_core::model::output_values::serialize(&values, serde_json::value::Serializer)
                .map_err(value_error)?;
        Ok(json.to_string())
    }

    /// Removes the key of parameter `name` at `ms` in segment `segment` (0-based), or changes
    /// its easing. `action` is `remove` or `ease`. Without keys it holds its first key's value.
    #[pyo3(signature = (scene, id, name, action, segment, ms, ease=None))]
    #[allow(clippy::too_many_arguments)]
    fn edit_param_key(
        &mut self,
        scene: &str,
        id: &str,
        name: &str,
        action: &str,
        segment: usize,
        ms: f64,
        ease: Option<&str>,
    ) -> PyResult<()> {
        let (scene_value, id_value) = (scene_id(scene)?, element_id(id)?);
        let (component, index, _) = self.scalar_param(&scene_value, &id_value, name)?;
        let ParamValue::Scalar(fairyflow_core::VarValue::Keys(keys)) =
            &component.params[index].value
        else {
            return Err(PyValueError::new_err(format!("{name} has no keys")));
        };
        let target = self.scene(&scene_value)?;
        let seg = *target
            .segments()
            .get(segment)
            .ok_or_else(|| PyValueError::new_err("that segment does not exist"))?
            .id();
        let at = fairyflow_core::timeline::round_to_frame(ms);
        let mut keys = keys.clone();
        let Some(at_index) = keys.iter().position(|k| k.seg == seg && k.at == at) else {
            return Err(PyLookupError::new_err("there is no key there"));
        };
        match action {
            "remove" => {
                keys.remove(at_index);
            }
            "ease" => keys[at_index].ease = easing(ease.unwrap_or("linear"))?,
            other => return Err(PyValueError::new_err(format!("unknown action {other}"))),
        }
        let value = if keys.is_empty() {
            let ParamValue::Scalar(fairyflow_core::VarValue::Keys(old)) =
                &component.params[index].value
            else {
                unreachable!("checked above");
            };
            match old.first() {
                Some(first) => fairyflow_core::VarValue::Const(first.v.clone()),
                None => return Ok(()),
            }
        } else {
            fairyflow_core::VarValue::Keys(keys)
        };
        self.set_param_value(scene_value, id_value, component, index, value)
    }
}
