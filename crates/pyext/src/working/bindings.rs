//! Bindings of the console document.

use super::*;

#[pymethods]
impl ConsoleDocument {
    /// Binds a property to expression text. Element references may be written as `⟨id⟩`
    /// tokens, which become names the property's element can use. Returns the stored text.
    pub(super) fn set_expression(
        &mut self,
        scene: &str,
        id: &str,
        key: &str,
        text: &str,
    ) -> PyResult<String> {
        let scene_value = scene_id(scene)?;
        let element = element_id(id)?;
        let key = prop_key(key)?;
        let target = self.scene(&scene_value)?;
        let text = fairyflow_core::expr::scope::relativize(target, &element, text)
            .map_err(PyValueError::new_err)?;
        let expr = fairyflow_core::expr::scope::check_with_functions(
            target,
            self.working.document().settings(),
            &element,
            key,
            &text,
            &|name| self.calls.has(name),
        )
        .map_err(|e| check_error(&text, e))?;
        // The fallback is what the expression gives now, so it can only differ from the live
        // value when something later breaks the expression (R-11).
        let ops =
            fairyflow_core::expr::edit::set_expression_ops(target, &element, key, expr.clone())
                .map_err(py_error)?;
        let preview = self
            .working
            .document()
            .preview_scene(&scene_value, &ops)
            .map_err(py_error)?;
        let (segment, ms) = self.at_for(&scene_value);
        let value = fairyflow_core::eval::evaluate_binding_with(
            &preview,
            self.working.document().settings(),
            segment,
            ms,
            &*self.context,
            &*self.calls,
            &self.working.document().place_for(&preview),
            &element,
            key,
        );
        let expr = match value {
            Some(value) => expr.with_fallback(value),
            None => expr,
        };
        let ops = fairyflow_core::expr::edit::set_expression_ops(
            self.scene(&scene_value)?,
            &element,
            key,
            expr,
        )
        .map_err(py_error)?;
        self.apply_all(ops)?;
        Ok(text)
    }

    /// How a property is set: `("expr", text)`, `("keys", count)` or `("const", None)`.
    pub(super) fn definition(
        &self,
        scene: &str,
        id: &str,
        key: &str,
    ) -> PyResult<(String, Option<String>)> {
        let element = self.find(scene, id)?;
        let key = prop_key(key)?;
        if let Some(expr) = element.expr(key) {
            return Ok(("expr".to_string(), Some(expr.text().to_string())));
        }
        if let Some(track) = key.as_property().and_then(|p| element.track(p)) {
            return Ok(("keys".to_string(), Some(track.len().to_string())));
        }
        Ok(("const".to_string(), None))
    }

    /// Replaces a binding by the value it gives now.
    pub(super) fn unbind(&mut self, scene: &str, id: &str, key: &str) -> PyResult<()> {
        let scene_value = scene_id(scene)?;
        let element = element_id(id)?;
        let key = prop_key(key)?;
        let (segment, ms) = self.at_for(&scene_value);
        let target = self.scene(&scene_value)?;
        let value = fairyflow_core::eval::evaluate_binding_with(
            target,
            self.working.document().settings(),
            segment,
            ms,
            &*self.context,
            &*self.calls,
            &self.working.document().place_for(target),
            &element,
            key,
        )
        .ok_or_else(|| PyValueError::new_err(format!("{id}.{} is not bound", key.name())))?;
        let resolved = self.resolved(&scene_value)?;
        let current = resolved
            .get(&element)
            .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))?;
        let b = current.local_bounds;
        let now = fairyflow_core::expr::edit::Current {
            value,
            position: (current.local.x, current.local.y),
            bounds: (b.x, b.y, b.w, b.h),
        };
        let ops = fairyflow_core::expr::edit::unbind_ops(target, &element, key, &now)
            .map_err(py_error)?;
        self.apply_all(ops)
    }

    #[pyo3(signature = (scene, id, name=None))]
    pub(super) fn rename_element(
        &mut self,
        scene: &str,
        id: &str,
        name: Option<String>,
    ) -> PyResult<()> {
        check_new_name(name.as_deref())?;
        let id = element_id(id)?;
        // No name takes the name away: the element is reached by its ID again.
        let scene_value = scene_id(scene)?;
        let found = self.scene(&scene_value)?;
        let ops = match &name {
            Some(name) => fairyflow_core::expr::edit::rename_ops(
                found,
                &fairyflow_core::expr::edit::RenameTarget::Element(id),
                name,
            ),
            None => fairyflow_core::expr::edit::clear_name_ops(found, &id),
        }
        .map_err(py_error)?;
        for op in ops {
            self.apply(op)?;
        }
        Ok(())
    }

    /// Renames a variable and rewrites what reads it.
    #[pyo3(signature = (scene, name, new_name, owner=None))]
    pub(super) fn rename_variable(
        &mut self,
        scene: &str,
        name: &str,
        new_name: &str,
        owner: Option<&str>,
    ) -> PyResult<()> {
        check_new_name(Some(new_name))?;
        let scene_value = scene_id(scene)?;
        let target = fairyflow_core::expr::edit::RenameTarget::Variable(
            owner.map(element_id).transpose()?,
            name.to_string(),
        );
        let ops =
            fairyflow_core::expr::edit::rename_ops(self.scene(&scene_value)?, &target, new_name)
                .map_err(py_error)?;
        for op in ops {
            self.apply(op)?;
        }
        Ok(())
    }
}
