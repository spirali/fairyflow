//! Shapes of the console document.

use super::styles::{self, split_changes};
use super::*;

#[pymethods]
impl ConsoleDocument {
    /// Merges `changes` into an element's fields. A null removes a field. Appearance
    /// properties are set on the element itself, where a null `fill` is no fill.
    pub(super) fn set_fields(&mut self, scene: &str, id: &str, changes: &str) -> PyResult<()> {
        let (changes, appearance) = split_changes(parse_object(changes)?);
        if changes.is_empty() {
            return self.set_own(scene, id, appearance);
        }
        let element = self.find(scene, id)?;
        let mut fields = match serde_json::to_value(element.kind()).map_err(value_error)? {
            Value::Object(object) => object,
            _ => unreachable!("a kind is always an object"),
        };
        for (key, value) in changes {
            if value.is_null() {
                fields.remove(&key);
            } else {
                fields.insert(key, value);
            }
        }
        let kind: ElementKind =
            serde_json::from_value(Value::Object(fields)).map_err(value_error)?;
        self.apply(Op::SetElementKind {
            scene: scene_id(scene)?,
            id: element_id(id)?,
            kind,
        })?;
        if appearance.is_empty() {
            Ok(())
        } else {
            self.set_own(scene, id, appearance)
        }
    }

    /// Merges `changes` into an element's scale, rotation, opacity and pivot.
    pub(super) fn set_transform(&mut self, scene: &str, id: &str, changes: &str) -> PyResult<()> {
        let element = self.find(scene, id)?;
        let mut fields = match serde_json::to_value(element.transform()).map_err(value_error)? {
            Value::Object(object) => object,
            _ => unreachable!("a transform is always an object"),
        };
        for (key, value) in parse_object(changes)? {
            if value.is_null() {
                fields.remove(&key);
            } else {
                fields.insert(key, value);
            }
        }
        let transform: Transform =
            serde_json::from_value(Value::Object(fields)).map_err(value_error)?;
        self.apply(Op::SetTransform {
            scene: scene_id(scene)?,
            id: element_id(id)?,
            transform,
        })
    }

    /// Replaces how an element is placed, from `{"x", "y"}` or `{"at": {...}}` JSON.
    pub(super) fn set_placement(&mut self, scene: &str, id: &str, placement: &str) -> PyResult<()> {
        let placement: Placement = serde_json::from_str(placement).map_err(value_error)?;
        self.apply(Op::SetPlacement {
            scene: scene_id(scene)?,
            id: element_id(id)?,
            placement,
        })
    }

    /// Adds an element from its JSON fields and returns its ID.
    #[pyo3(signature = (scene, fields, name=None, parent=None, index=None))]
    pub(super) fn insert(
        &mut self,
        scene: &str,
        fields: &str,
        name: Option<String>,
        parent: Option<String>,
        index: Option<usize>,
    ) -> PyResult<String> {
        check_new_name(name.as_deref())?;
        let scene = scene_id(scene)?;
        let mut object = parse_object(fields)?;
        if let Some(style) = object.get("style").and_then(Value::as_str) {
            self.check_style(style)?;
        }
        let kind: ElementKind =
            serde_json::from_value(Value::Object(object.clone())).map_err(value_error)?;
        let id = self
            .working
            .next_element_id(&scene, kind.id_prefix())
            .map_err(py_error)?;
        object.insert("id".to_string(), Value::String(id.to_string()));
        let element: Element =
            serde_json::from_value(Value::Object(object)).map_err(value_error)?;
        let element = element.with_plain_link();
        let parent = parent.as_deref().map(element_id).transpose()?;
        self.insert_at(&scene, parent, index, element)?;
        if let Some(name) = name {
            self.apply(Op::RenameElement {
                scene,
                id,
                name: Some(name),
            })?;
        }
        Ok(id.to_string())
    }

    /// What setting `member` of `ids` to the JSON `value` would leave the elements as, by the
    /// core's rules, without changing anything: their JSON in the order given. It is what the
    /// panel previews, so a test can hold it against the console's own assignment (T110).
    pub(super) fn preview_member(
        &self,
        scene: &str,
        ids: Vec<String>,
        member: &str,
        value: &str,
    ) -> PyResult<Vec<String>> {
        use fairyflow_core::edit::{MemberValue, SetContext, set_member};
        let scene_value = scene_id(scene)?;
        let ids = ids
            .iter()
            .map(|id| element_id(id))
            .collect::<PyResult<Vec<_>>>()?;
        let member = [
            "scale",
            "align",
            "corner_radius",
            "padding",
            "font",
            "color",
            "size",
            "weight",
            "italic",
            "stretch",
        ]
        .into_iter()
        .find(|m| *m == member)
        .or_else(|| fairyflow_core::member::by_name(member).map(|m| m.name))
        .ok_or_else(|| value_error(format!("{member} has no preview")))?;
        let json: Value = serde_json::from_str(value).map_err(value_error)?;
        let value = match &json {
            Value::Bool(on) => MemberValue::Bool(*on),
            Value::Number(n) => MemberValue::Number(n.as_f64().unwrap_or(0.0)),
            Value::String(text) => MemberValue::Text(text.clone()),
            Value::Array(pair) => match pair.as_slice() {
                [a, b] => MemberValue::Pair(a.as_f64().unwrap_or(0.0), b.as_f64().unwrap_or(0.0)),
                _ => return Err(value_error("a pair needs two numbers")),
            },
            _ => MemberValue::Null,
        };
        let resolved = self.resolved(&scene_value)?;
        let context = SetContext {
            playhead: self.playhead,
            record: self.record,
            settings: self.working.document().settings(),
            resolved: Some(&resolved),
            preview: false,
        };
        let outcome = set_member(self.scene(&scene_value)?, &ids, member, &value, &context)
            .map_err(py_error)?;
        let after = self
            .working
            .document()
            .preview_scene(&scene_value, &outcome.edit.ops)
            .map_err(py_error)?;
        ids.iter()
            .map(|id| {
                let element = after
                    .element(id)
                    .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))?;
                let view = styles::element_view(element)?;
                serde_json::to_string(&view).map_err(value_error)
            })
            .collect()
    }

    /// Puts elements in a new group and returns the group's ID (feature 024: the rules are the
    /// core's).
    pub(super) fn group(
        &mut self,
        scene: &str,
        ids: Vec<String>,
        name: Option<String>,
    ) -> PyResult<String> {
        check_new_name(name.as_deref())?;
        let scene_value = scene_id(scene)?;
        let ids = ids
            .iter()
            .map(|id| element_id(id))
            .collect::<PyResult<Vec<_>>>()?;
        let group = self
            .working
            .next_element_id(&scene_value, "group")
            .map_err(py_error)?;
        let ops = fairyflow_core::layout::group_ops(self.scene(&scene_value)?, &ids, group, name)
            .map_err(py_error)?;
        self.apply_all(ops)?;
        Ok(group.to_string())
    }

    /// Dissolves a group and returns the IDs of its children, now in its place.
    pub(super) fn ungroup(&mut self, scene: &str, id: &str) -> PyResult<Vec<String>> {
        let scene_value = scene_id(scene)?;
        let id = element_id(id)?;
        let resolved = self.resolved(&scene_value)?;
        let target = self.scene(&scene_value)?;
        let children: Vec<String> = target
            .element(&id)
            .map(|e| e.children().iter().map(|c| c.id().to_string()).collect())
            .unwrap_or_default();
        let ops = fairyflow_core::layout::ungroup_ops(target, &resolved, &id).map_err(py_error)?;
        self.apply_all(ops)?;
        Ok(children)
    }

    /// Copies an element next to the original, sharing its drawing files, and returns the copy's
    /// ID.
    pub(super) fn duplicate_element(&mut self, scene: &str, id: &str) -> PyResult<String> {
        let clip = self.copy_snapshot(scene, vec![id.to_string()])?;
        let (ids, _) = self.instantiate_into(scene, &clip, None, None, "share", false, true)?;
        Ok(ids.into_iter().next().expect("one root gives one copy"))
    }

    /// A snapshot of the elements `ids` as a clip, in JSON. Roots inside other roots are dropped.
    pub(super) fn copy_snapshot(&self, scene: &str, ids: Vec<String>) -> PyResult<String> {
        let scene_value = scene_id(scene)?;
        let ids = ids
            .iter()
            .map(|id| element_id(id))
            .collect::<PyResult<Vec<_>>>()?;
        let resolved = self.resolved(&scene_value)?;
        let clip = fairyflow_core::copy::snapshot(self.scene(&scene_value)?, &ids, &*resolved)
            .map_err(py_error)?;
        serde_json::to_string(&clip).map_err(value_error)
    }

    /// Inserts the copies of a clip into `scene` and returns their IDs and the report text.
    /// They go at `index` and after it in `parent` (the end of `parent`, or of the top level,
    /// without `index`). With `after_source` each goes right after its own source instead, in
    /// the source's parent, and `parent` and `index` are ignored. `drawings` is "copy" or
    /// "share".
    #[pyo3(signature = (scene, clip, parent=None, index=None, drawings="copy", keep_names=true, after_source=false))]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn instantiate_into(
        &mut self,
        scene: &str,
        clip: &str,
        parent: Option<String>,
        index: Option<usize>,
        drawings: &str,
        keep_names: bool,
        after_source: bool,
    ) -> PyResult<(Vec<String>, String)> {
        use fairyflow_core::copy::{CopyOptions, DrawingsChoice};
        let clip: fairyflow_core::copy::Clip = serde_json::from_str(clip).map_err(value_error)?;
        let scene_value = scene_id(scene)?;
        let parent = parent.as_deref().map(element_id).transpose()?;
        let drawings = match drawings {
            "copy" => DrawingsChoice::Copy,
            "share" => DrawingsChoice::Share,
            other => {
                return Err(PyValueError::new_err(format!(
                    "drawings must be \"copy\" or \"share\", not {other:?}"
                )));
            }
        };
        let target = self.scene(&scene_value)?.clone();
        let mut options = CopyOptions::new(scene_value.clone());
        options.drawings = drawings;
        options.keep_names = keep_names;
        options.in_place = after_source;
        if !after_source && let Some(parent) = &parent {
            let element = target
                .element(parent)
                .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {parent}")))?;
            if !element.kind().can_have_children() {
                return Err(py_error(OpError::CannotHaveChildren(
                    element.kind().name().to_string(),
                )));
            }
            let resolved = self.resolved(&scene_value)?;
            options.parent_origin = resolved
                .get(parent)
                .map_or((0.0, 0.0), |e| e.transform.apply(0.0, 0.0));
            options.parent = Some(*parent);
        }
        let working = &mut self.working;
        let mut next = |prefix: &str| working.next_element_id(&scene_value, prefix);
        let mut made = fairyflow_core::copy::instantiate(&clip, &target, &mut next, &options)
            .map_err(py_error)?;
        if !made.drawing_paths.is_empty() {
            let mut copies = Vec::new();
            for path in &made.drawing_paths {
                copies.push(self.copy_drawing_file(path)?);
            }
            fairyflow_core::copy::rewrite_drawing_paths(&mut made.roots, &copies);
        }
        let ids: Vec<String> = made.roots.iter().map(|r| r.id().to_string()).collect();
        for (offset, element) in made.roots.into_iter().enumerate() {
            if after_source {
                let source = *clip.roots[offset].element.id();
                let (source_parent, source_index) = self
                    .scene(&scene_value)?
                    .locate(&source)
                    .map(|(p, i)| (p.map(|p| *p.id()), i))
                    .ok_or_else(|| {
                        PyLookupError::new_err(format!("no element with ID {source}"))
                    })?;
                self.insert_at(&scene_value, source_parent, Some(source_index + 1), element)?;
            } else {
                let at = index.map(|i| i + offset);
                self.insert_at(&scene_value, parent, at, element)?;
            }
        }
        Ok((ids, made.report.to_string()))
    }

    /// Copies a drawing's `.kra` file to the first free `name2.kra`, `name3.kra`, ... beside it,
    /// and returns the new project path. A command that fails removes the copy.
    pub(super) fn copy_drawing_file(&mut self, path: &str) -> PyResult<String> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let source = fairyflow_raster::image_cache::image_file(&self.context, path);
        if !source.is_file() {
            return Err(PyValueError::new_err(format!("{path} does not exist")));
        }
        let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
        let (stem, extension) = name.rsplit_once('.').unwrap_or((name, "kra"));
        let base = match stem.trim_end_matches(|c: char| c.is_ascii_digit()) {
            "" => stem,
            trimmed => trimmed,
        };
        let temporary = source.with_file_name(format!(
            ".copy-{}-{}.{extension}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        std::fs::copy(&source, &temporary).map_err(|e| {
            pyo3::exceptions::PyOSError::new_err(format!("could not copy {path}: {e}"))
        })?;
        let claimed = fairyflow_server::assets::claim_first_free(
            &self.context,
            |n| {
                let file = format!("{base}{}.{extension}", n + 1);
                if folder.is_empty() {
                    file
                } else {
                    format!("{folder}/{file}")
                }
            },
            &temporary,
        );
        let _ = std::fs::remove_file(&temporary);
        let created = claimed.map_err(pyo3::exceptions::PyOSError::new_err)?;
        self.created.push(fairyflow_raster::image_cache::image_file(
            &self.context,
            &created,
        ));
        Ok(created)
    }

    #[pyo3(signature = (scene, id, parent=None, index=None))]
    pub(super) fn reparent(
        &mut self,
        scene: &str,
        id: &str,
        parent: Option<String>,
        index: Option<usize>,
    ) -> PyResult<()> {
        let scene_value = scene_id(scene)?;
        let parent = parent.as_deref().map(element_id).transpose()?;
        let index = match index {
            Some(index) => index,
            None => match &parent {
                None => self.scene(&scene_value)?.elements().len(),
                Some(target) => self
                    .scene(&scene_value)?
                    .element(target)
                    .map_or(0, |e| e.children().len()),
            },
        };
        self.apply(Op::ReparentElement {
            scene: scene_value,
            id: element_id(id)?,
            parent,
            index,
        })
    }

    /// The y of a formula's main baseline on the slide, and how far below the top of its box
    /// that is, in slide pixels.
    pub(super) fn formula_baseline(&self, scene: &str, id: &str) -> PyResult<(f64, f64)> {
        let id_value = element_id(id)?;
        let resolved = self.resolved(&scene_id(scene)?)?;
        let element = resolved
            .get(&id_value)
            .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))?;
        let fairyflow_core::ResolvedKind::Math { baseline, .. } = element.kind else {
            return Err(PyValueError::new_err(format!("{id} is not a formula")));
        };
        let b = element.local_bounds;
        let stretch = element.transform.c.hypot(element.transform.d);
        Ok((
            element.transform.apply(b.x, b.y + baseline).1,
            baseline * stretch,
        ))
    }

    /// The box around an element on the slide, as `(x, y, w, h)`.
    pub(super) fn bounds(&self, scene: &str, id: &str) -> PyResult<(f64, f64, f64, f64)> {
        let id_value = element_id(id)?;
        let b = self
            .resolved(&scene_id(scene)?)?
            .bounds_of(&id_value)
            .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))?;
        Ok((b.x, b.y, b.w, b.h))
    }

    /// How many slide pixels one unit of an element's own width and height covers, as `(x, y)`:
    /// the stretch of its transform, which turning does not change.
    pub(super) fn size_scale(&self, scene: &str, id: &str) -> PyResult<(f64, f64)> {
        let id_value = element_id(id)?;
        let resolved = self.resolved(&scene_id(scene)?)?;
        let transform = resolved
            .get(&id_value)
            .map(|e| e.transform)
            .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))?;
        Ok((
            transform.a.hypot(transform.b),
            transform.c.hypot(transform.d),
        ))
    }

    /// Where a component's port is on the slide, now.
    pub(super) fn port_point(&self, scene: &str, id: &str, name: &str) -> PyResult<(f64, f64)> {
        use fairyflow_core::{Anchor, PortAt};
        let scene_value = scene_id(scene)?;
        let id_value = element_id(id)?;
        let found = self.scene(&scene_value)?;
        let element = found
            .element(&id_value)
            .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))?;
        let ElementKind::Component(component) = element.kind() else {
            return Err(PyValueError::new_err(format!(
                "{} is not a component",
                element.label()
            )));
        };
        let port = component
            .ports
            .iter()
            .find(|p| p.name == name)
            .ok_or_else(|| {
                PyLookupError::new_err(format!("{} has no port {name:?}", element.label()))
            })?;
        let resolved = self.resolved(&scene_value)?;
        let place = |target: &ElementId, fx: f64, fy: f64| -> PyResult<(f64, f64)> {
            let current = resolved
                .get(target)
                .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {target}")))?;
            let b = current.local_bounds;
            Ok(current.transform.apply(b.x + fx * b.w, b.y + fy * b.h))
        };
        match &port.at {
            PortAt::Point { at: (x, y) } => {
                let current = resolved
                    .get(&id_value)
                    .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))?;
                Ok(current.transform.apply(x.to_f64(), y.to_f64()))
            }
            PortAt::Anchor { child, anchor } => {
                let mut at = element;
                for step in child {
                    at = at
                        .children()
                        .iter()
                        .find(|c| c.name() == Some(step.as_str()))
                        .ok_or_else(|| {
                            PyLookupError::new_err(format!("port {name} names a missing child"))
                        })?;
                }
                let (fx, fy) = match anchor {
                    Anchor::Left => (0.0, 0.5),
                    Anchor::Right => (1.0, 0.5),
                    Anchor::Top => (0.5, 0.0),
                    Anchor::Bottom => (0.5, 1.0),
                    Anchor::TopLeft => (0.0, 0.0),
                    Anchor::TopRight => (1.0, 0.0),
                    Anchor::BottomLeft => (0.0, 1.0),
                    Anchor::BottomRight => (1.0, 1.0),
                    Anchor::Fraction(fx, fy) => (fx.to_f64(), fy.to_f64()),
                    // A formula's baseline anchor is on its baseline.
                    Anchor::Baseline => match resolved.get(at.id()) {
                        Some(found) => match found.kind {
                            fairyflow_core::ResolvedKind::Math { baseline, .. }
                                if found.local_bounds.h > 0.0 =>
                            {
                                (0.5, baseline / found.local_bounds.h)
                            }
                            _ => (0.5, 0.5),
                        },
                        None => (0.5, 0.5),
                    },
                    _ => (0.5, 0.5),
                };
                place(at.id(), fx, fy)
            }
        }
    }

    /// The position `x` and `y` report, on the slide.
    pub(super) fn position(&self, scene: &str, id: &str) -> PyResult<(f64, f64)> {
        let id_value = element_id(id)?;
        let resolved = self.resolved(&scene_id(scene)?)?;
        resolved
            .get(&id_value)
            .map(|e| e.slide_position())
            .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))
    }

    /// An element's shape at the playhead, on the slide, as JSON.
    pub(super) fn shape_on_slide(&self, scene: &str, id: &str) -> PyResult<String> {
        let (scene_value, id_value) = (scene_id(scene)?, element_id(id)?);
        let element = self.find(scene, id)?;
        let at = self.at_for(&scene_value);
        let current = value_at(self.scene(&scene_value)?, element, Property::Shape, at, &[]);
        let shape = current
            .as_shape()
            .ok_or_else(|| PyValueError::new_err(format!("{id} has no nodes")))?;
        let frame = self.shape_frame(&scene_value, &id_value)?;
        serde_json::to_string(&mapped_shape(shape, frame)?).map_err(value_error)
    }

    /// A shape given on the slide, in an element's shape frame, as JSON.
    pub(super) fn shape_from_slide(&self, scene: &str, id: &str, shape: &str) -> PyResult<String> {
        let (scene_value, id_value) = (scene_id(scene)?, element_id(id)?);
        let shape: fairyflow_core::Shape = serde_json::from_str(shape).map_err(value_error)?;
        let frame = self.shape_frame(&scene_value, &id_value)?;
        let local = mapped_shape(&shape, frame.inverse())?;
        serde_json::to_string(&local).map_err(value_error)
    }

    /// Changes an element's shape, given on the slide, under the editing rules. On a pinned path,
    /// a moved first or last node moves that end and the other nodes stay put (FR-007a).
    pub(super) fn set_shape(&mut self, scene: &str, id: &str, shape: &str) -> PyResult<()> {
        let scene_value = scene_id(scene)?;
        let element = self.find(scene, id)?.clone();
        if element.kind().is_pinned_path() {
            let on_slide: fairyflow_core::Shape =
                serde_json::from_str(shape).map_err(value_error)?;
            let current: fairyflow_core::Shape =
                serde_json::from_str(&self.shape_on_slide(scene, id)?).map_err(value_error)?;
            if fairyflow_core::timeline::moves_pinned_end(&element, &current, &on_slide) {
                let resolved = self.resolved(&scene_value)?;
                let ops = fairyflow_core::timeline::move_pinned_nodes(
                    self.scene(&scene_value)?,
                    &element,
                    &resolved,
                    &on_slide,
                )
                .map_err(py_error)?;
                return self.apply_all(ops);
            }
        }
        let local = self.shape_from_slide(scene, id, shape)?;
        let local: fairyflow_core::Shape = serde_json::from_str(&local).map_err(value_error)?;
        self.edit_values(
            &scene_id(scene)?,
            vec![(
                element_id(id)?,
                Property::Shape,
                TrackValue::Shape(Arc::new(local)),
            )],
        )
    }

    /// Adds a node on `segment` at `t` in the shape and every shape key.
    pub(super) fn insert_node(
        &mut self,
        scene: &str,
        id: &str,
        segment: usize,
        t: f64,
    ) -> PyResult<()> {
        let element = self.find(scene, id)?.clone();
        let ops = fairyflow_core::timeline::insert_node(
            self.scene(&scene_id(scene)?)?,
            &element,
            segment,
            t,
        )
        .map_err(py_error)?;
        self.apply_all(ops)
    }

    /// Removes node `index` from the shape and every shape key.
    pub(super) fn delete_node(&mut self, scene: &str, id: &str, index: usize) -> PyResult<()> {
        let element = self.find(scene, id)?.clone();
        let ops =
            fairyflow_core::timeline::delete_node(self.scene(&scene_id(scene)?)?, &element, index)
                .map_err(py_error)?;
        self.apply_all(ops)
    }

    /// Unpins a path: drops its end and bakes the current mapping into its nodes (feature 012).
    pub(super) fn unpin(&mut self, scene: &str, id: &str) -> PyResult<()> {
        let element = self.find(scene, id)?.clone();
        let scene_value = scene_id(scene)?;
        let resolved = self.resolved(&scene_value)?;
        let ops = fairyflow_core::timeline::unpin(self.scene(&scene_value)?, &element, &resolved)
            .map_err(py_error)?;
        self.apply_all(ops)
    }

    /// An open path's resolved start and end on the slide, after clipping.
    pub(super) fn arrow_points(&self, scene: &str, id: &str) -> PyResult<((f64, f64), (f64, f64))> {
        let id_value = element_id(id)?;
        let resolved = self.resolved(&scene_id(scene)?)?;
        let element = resolved
            .get(&id_value)
            .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))?;
        let fairyflow_core::ResolvedKind::Path {
            ends: Some(ends), ..
        } = &element.kind
        else {
            return Err(PyValueError::new_err(format!("{id} is not an open path")));
        };
        let t = element.transform;
        Ok((
            t.apply(ends.start.0, ends.start.1),
            t.apply(ends.end.0, ends.end.1),
        ))
    }

    /// A point on the slide in the coordinates of an element's parent.
    pub(super) fn slide_to_parent(
        &self,
        scene: &str,
        id: &str,
        x: f64,
        y: f64,
    ) -> PyResult<(f64, f64)> {
        let id_value = element_id(id)?;
        let resolved = self.resolved(&scene_id(scene)?)?;
        let element = resolved
            .get(&id_value)
            .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))?;
        Ok(resolved
            .parent_transform(element)
            .inverse()
            .map_or((x, y), |i| i.apply(x, y)))
    }

    /// An element's evaluated position in its parent.
    pub(super) fn local_position(&self, scene: &str, id: &str) -> PyResult<(f64, f64)> {
        let id_value = element_id(id)?;
        let resolved = self.resolved(&scene_id(scene)?)?;
        resolved
            .get(&id_value)
            .map(|e| (e.local.x, e.local.y))
            .ok_or_else(|| PyLookupError::new_err(format!("no element with ID {id}")))
    }

    /// The box of a tag or of some lines on the slide, or `None` if absent.
    #[pyo3(signature = (scene, id, tag=None, lines=None))]
    pub(super) fn part_bounds(
        &self,
        scene: &str,
        id: &str,
        tag: Option<String>,
        lines: Option<(u32, u32)>,
    ) -> PyResult<Option<(f64, f64, f64, f64)>> {
        let id_value = element_id(id)?;
        let wanted = part(tag, lines)?;
        Ok(self
            .resolved(&scene_id(scene)?)?
            .part_bounds(&id_value, &wanted)
            .map(|b| (b.x, b.y, b.w, b.h)))
    }

    pub(super) fn tag_baseline(
        &self,
        scene: &str,
        id: &str,
        tag: &str,
    ) -> PyResult<Option<(f64, f64)>> {
        let id_value = element_id(id)?;
        Ok(self
            .resolved(&scene_id(scene)?)?
            .tag_baseline(&id_value, tag))
    }
}
