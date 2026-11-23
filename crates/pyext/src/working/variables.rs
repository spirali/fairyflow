//! Variables of the console document.

use super::*;

#[pymethods]
impl ConsoleDocument {
    /// The variables of a group (`owner` an element ID) or of the slide (`None`), as
    /// `(name, type, kind)` where kind is `const`, `keys` or `expr`.
    #[pyo3(signature = (scene, owner=None))]
    pub(super) fn variables(
        &self,
        scene: &str,
        owner: Option<&str>,
    ) -> PyResult<Vec<(String, String, String)>> {
        let target = self.scene(&scene_id(scene)?)?;
        let vars = match owner {
            None => target.vars(),
            Some(id) => self.find(scene, id)?.vars(),
        };
        Ok(vars
            .iter()
            .map(|(name, var)| {
                let kind = match &var.value {
                    ff2_core::VarValue::Const(_) => "const",
                    ff2_core::VarValue::Keys(_) => "keys",
                    ff2_core::VarValue::Expr(_) => "expr",
                };
                (name.clone(), var.ty.name().to_string(), kind.to_string())
            })
            .collect())
    }

    /// One variable as the JSON a scene file holds, or `None`.
    #[pyo3(signature = (scene, name, owner=None))]
    pub(super) fn variable(
        &self,
        scene: &str,
        name: &str,
        owner: Option<&str>,
    ) -> PyResult<Option<String>> {
        let target = self.scene(&scene_id(scene)?)?;
        let vars = match owner {
            None => target.vars(),
            Some(id) => self.find(scene, id)?.vars(),
        };
        vars.get(name)
            .map(|v| serde_json::to_string(v).map_err(value_error))
            .transpose()
    }

    /// Sets or replaces a variable from its file JSON.
    #[pyo3(signature = (scene, name, json, owner=None))]
    pub(super) fn set_variable(
        &mut self,
        scene: &str,
        name: &str,
        json: &str,
        owner: Option<&str>,
    ) -> PyResult<()> {
        let var: ff2_core::Variable = serde_json::from_str(json).map_err(value_error)?;
        self.apply(Op::SetVariable {
            scene: scene_id(scene)?,
            owner: owner.map(element_id).transpose()?,
            name: name.to_string(),
            var: Some(var),
        })
    }

    #[pyo3(signature = (scene, name, owner=None))]
    pub(super) fn remove_variable(
        &mut self,
        scene: &str,
        name: &str,
        owner: Option<&str>,
    ) -> PyResult<()> {
        self.apply(Op::SetVariable {
            scene: scene_id(scene)?,
            owner: owner.map(element_id).transpose()?,
            name: name.to_string(),
            var: None,
        })
    }

    /// The value of a variable at the playhead, as JSON.
    #[pyo3(signature = (scene, name, owner=None))]
    pub(super) fn variable_value(
        &self,
        scene: &str,
        name: &str,
        owner: Option<&str>,
    ) -> PyResult<String> {
        let scene_value = scene_id(scene)?;
        let owner = owner.map(element_id).transpose()?;
        let (segment, ms) = self.at_for(&scene_value);
        let target = self.scene(&scene_value)?;
        let value = ff2_core::eval::evaluate_variable_with(
            target,
            self.working.document().settings(),
            segment,
            ms,
            &*self.context,
            &*self.calls,
            &self.working.document().place_for(target),
            owner.as_ref(),
            name,
        )
        .ok_or_else(|| PyLookupError::new_err(format!("no variable called {name}")))?;
        serde_json::to_string(&value).map_err(value_error)
    }

    /// Binds a variable to expression text. The expression is checked, and its fallback is the
    /// value it gives now.
    #[pyo3(signature = (scene, name, text, owner=None))]
    pub(super) fn set_variable_expression(
        &mut self,
        scene: &str,
        name: &str,
        text: &str,
        owner: Option<&str>,
    ) -> PyResult<String> {
        let scene_value = scene_id(scene)?;
        let owner_id = owner.map(element_id).transpose()?;
        let target = self.scene(&scene_value)?;
        let vars = match &owner_id {
            None => target.vars(),
            Some(id) => target
                .element(id)
                .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))?
                .vars(),
        };
        let check = |ty| {
            ff2_core::expr::scope::check_variable_with_functions(
                target,
                self.working.document().settings(),
                owner_id.as_ref(),
                ty,
                text,
                &|name| self.calls.has(name),
            )
        };
        // A new variable takes the type the expression has.
        let (ty, expr) = match vars.get(name) {
            Some(existing) => (
                existing.ty,
                check(existing.ty).map_err(|e| check_error(text, e))?,
            ),
            None => {
                use ff2_core::VarType::*;
                let mut found = None;
                let mut first_error = None;
                for ty in [Number, Point, Bool, Str, Color] {
                    match check(ty) {
                        Ok(expr) => {
                            found = Some((ty, expr));
                            break;
                        }
                        Err(e) => {
                            first_error.get_or_insert(e);
                        }
                    }
                }
                match (found, first_error) {
                    (Some(found), _) => found,
                    (None, Some(e)) => return Err(check_error(text, e)),
                    (None, None) => unreachable!(),
                }
            }
        };
        let first = ff2_core::Variable {
            ty,
            value: ff2_core::VarValue::Expr(expr.clone()),
        };
        let op = |var: ff2_core::Variable| Op::SetVariable {
            scene: scene_value.clone(),
            owner: owner_id.clone(),
            name: name.to_string(),
            var: Some(var),
        };
        let preview = self
            .working
            .document()
            .preview_scene(&scene_value, &[op(first.clone())])
            .map_err(py_error)?;
        let (segment, ms) = self.at_for(&scene_value);
        let value = ff2_core::eval::evaluate_variable_with(
            &preview,
            self.working.document().settings(),
            segment,
            ms,
            &*self.context,
            &*self.calls,
            &self.working.document().place_for(&preview),
            owner_id.as_ref(),
            name,
        );
        let expr = match value {
            Some(value) => expr.with_fallback(value),
            None => expr,
        };
        self.apply(op(ff2_core::Variable {
            ty,
            value: ff2_core::VarValue::Expr(expr),
        }))?;
        Ok(text.to_string())
    }

    /// Keys a variable at a moment (the playhead's segment and time by default).
    #[pyo3(signature = (scene, name, value, ease, owner=None, segment=None, ms=None))]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn key_variable(
        &mut self,
        scene: &str,
        name: &str,
        value: &str,
        ease: &str,
        owner: Option<&str>,
        segment: Option<usize>,
        ms: Option<f64>,
    ) -> PyResult<()> {
        let scene_value = scene_id(scene)?;
        let owner_id = owner.map(element_id).transpose()?;
        let target = self.scene(&scene_value)?;
        let vars = match &owner_id {
            None => target.vars(),
            Some(id) => target
                .element(id)
                .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))?
                .vars(),
        };
        let var = vars
            .get(name)
            .ok_or_else(|| PyLookupError::new_err(format!("no variable called {name}")))?;
        let json: Value = serde_json::from_str(value).map_err(value_error)?;
        let value = var
            .ty
            .value_from_json(json)
            .map_err(PyValueError::new_err)?;
        let (playhead_segment, playhead_ms) = self.at_for(&scene_value);
        let index = segment.unwrap_or(playhead_segment);
        let seg = target
            .segments()
            .get(index)
            .ok_or_else(|| PyValueError::new_err("that segment does not exist"))?
            .id()
            .clone();
        let at = ff2_core::timeline::round_to_frame(ms.unwrap_or(playhead_ms));
        let mut keys = match &var.value {
            ff2_core::VarValue::Keys(keys) => keys.clone(),
            // The value it has now is kept as the first key, so keying adds a change.
            ff2_core::VarValue::Const(old) => vec![Key {
                seg: target.segments()[0].id().clone(),
                at: 0,
                v: old.clone(),
                ease: Ease::Linear,
            }],
            ff2_core::VarValue::Expr(_) => {
                return Err(PyValueError::new_err(format!(
                    "{name} is bound to an expression; unbind it first"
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
        let existing = matches!(var.value, ff2_core::VarValue::Keys(_));
        if existing {
            self.apply(Op::SetVariableTrack {
                scene: scene_value,
                owner: owner_id,
                name: name.to_string(),
                track: keys,
            })
        } else {
            self.apply(Op::SetVariable {
                scene: scene_value,
                owner: owner_id,
                name: name.to_string(),
                var: Some(ff2_core::Variable {
                    ty: var.ty,
                    value: ff2_core::VarValue::Keys(keys),
                }),
            })
        }
    }

    /// Removes the key of a variable at `ms` in segment `segment` (0-based), or changes its
    /// easing. `action` is `remove` or `ease`.
    #[pyo3(signature = (scene, name, action, segment, ms, ease=None, owner=None))]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn edit_variable_key(
        &mut self,
        scene: &str,
        name: &str,
        action: &str,
        segment: usize,
        ms: f64,
        ease: Option<&str>,
        owner: Option<&str>,
    ) -> PyResult<()> {
        let scene_value = scene_id(scene)?;
        let owner_id = owner.map(element_id).transpose()?;
        let target = self.scene(&scene_value)?;
        let vars = match &owner_id {
            None => target.vars(),
            Some(id) => target
                .element(id)
                .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))?
                .vars(),
        };
        let var = vars
            .get(name)
            .ok_or_else(|| PyLookupError::new_err(format!("no variable called {name}")))?;
        let ff2_core::VarValue::Keys(keys) = &var.value else {
            return Err(PyValueError::new_err(format!("{name} has no keys")));
        };
        let seg = target
            .segments()
            .get(segment)
            .ok_or_else(|| PyValueError::new_err("that segment does not exist"))?
            .id()
            .clone();
        let at = ff2_core::timeline::round_to_frame(ms);
        let mut keys = keys.clone();
        let Some(index) = keys.iter().position(|k| k.seg == seg && k.at == at) else {
            return Err(PyLookupError::new_err("there is no key there"));
        };
        match action {
            "remove" => {
                keys.remove(index);
            }
            "ease" => keys[index].ease = easing(ease.unwrap_or("linear"))?,
            other => return Err(PyValueError::new_err(format!("unknown action {other}"))),
        }
        if keys.is_empty() {
            // Without keys it holds the value it had at the last one.
            let last = var.clone();
            let value = match &last.value {
                ff2_core::VarValue::Keys(old) => old.first().map(|k| k.v.clone()),
                _ => None,
            };
            return self.apply(Op::SetVariable {
                scene: scene_value,
                owner: owner_id,
                name: name.to_string(),
                var: value.map(|v| ff2_core::Variable::constant(var.ty, v)),
            });
        }
        self.apply(Op::SetVariableTrack {
            scene: scene_value,
            owner: owner_id,
            name: name.to_string(),
            track: keys,
        })
    }

    /// The project's constants as `(name, JSON value)`.
    pub(super) fn constants(&self) -> PyResult<Vec<(String, String)>> {
        self.working
            .document()
            .settings()
            .constants
            .iter()
            .map(|(name, value)| {
                serde_json::to_string(&value.to_value())
                    .map(|json| (name.clone(), json))
                    .map_err(value_error)
            })
            .collect()
    }
}
