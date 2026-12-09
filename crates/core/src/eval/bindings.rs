//! Bound properties and variables inside the resolver (feature 017).
//!
//! An expression is evaluated the first time something asks for its property, and the answer
//! is kept for the rest of the moment. A property that is asked for while it is being
//! computed is a cycle: it takes its fallback and adds a diagnostic. Properties without
//! expressions take the fast path and cost what they always did.

use super::{
    Affine, Animated, Bounds, Diagnostic, Measurer, Resolver, Slot, TextMetrics, part_rect,
};
use crate::Direction;
use crate::color::Color;
use crate::expr::interp::{self, Level, When};
use crate::expr::types::SHORT_FORM_MESSAGE;
use crate::expr::{Env, EvalValue, Expr, Problem, eval};
use crate::model::{ElementKind, Origin, Paint, Part, Variable};
use crate::track::{PropKey, Value, ValueType, sample};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

mod clamp;
use clamp::clamp;
mod outputs;
mod ports;

/// A text or code element as it is drawn: with its substitutions made.
pub(super) enum Shown {
    Text(crate::model::Text),
    Code(crate::model::Code),
}

/// Stands for the slide wherever an element index is expected.
pub(super) const SLIDE: usize = usize::MAX;

/// The anchor points of a box, as fractions of its width and height.
pub(crate) const ANCHORS: [(&str, f64, f64); 9] = [
    ("top_left", 0.0, 0.0),
    ("top_center", 0.5, 0.0),
    ("top_right", 1.0, 0.0),
    ("left_center", 0.0, 0.5),
    ("center", 0.5, 0.5),
    ("right_center", 1.0, 0.5),
    ("bottom_left", 0.0, 1.0),
    ("bottom_center", 0.5, 1.0),
    ("bottom_right", 1.0, 1.0),
];

/// A number read from an element's bounds.
type Side = fn(Bounds) -> f64;

/// The members that read one side, or the middle, of an element's bounds.
const SIDES: [(&str, Side); 8] = [
    ("x", |b| b.x),
    ("y", |b| b.y),
    ("left", |b| b.x),
    ("top", |b| b.y),
    ("right", |b| b.x + b.w),
    ("bottom", |b| b.y + b.h),
    ("center_x", |b| b.center().0),
    ("center_y", |b| b.center().1),
];

/// A bound property or a variable that is being computed.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) enum Entry {
    Prop(usize, PropKey),
    Var(Option<usize>, String),
}

/// Where an expression is read from.
#[derive(Clone, Copy)]
pub(super) struct Context {
    /// What `self` means: the owner of the property, or the group that owns a variable.
    pub(super) me: Option<usize>,
    /// The group whose names resolve first; `None` is the slide.
    pub(super) scope: Option<usize>,
    /// The coordinates geometry is converted into; `None` is the slide.
    pub(super) space: Option<usize>,
    /// The property being evaluated, for `fill` and `rel`.
    pub(super) key: Option<PropKey>,
}

/// A box in some element's own coordinates, or the slide's.
struct Region {
    rect: Bounds,
    /// Whose coordinates `rect` is in; `None` is the slide.
    node: Option<usize>,
    baseline: Option<f64>,
}

fn node_of(index: usize) -> Option<usize> {
    (index != SLIDE).then_some(index)
}

fn index_of(node: Option<usize>) -> usize {
    node.unwrap_or(SLIDE)
}

impl<'a, M: Measurer> Resolver<'a, M> {
    // ----- Bound properties -----

    /// The value of a bound property, or `None` when the element does not bind it. A failing
    /// expression gives its fallback.
    pub(super) fn expr_value(&mut self, node: usize, key: PropKey) -> Option<EvalValue> {
        let element = self.nodes[node].element;
        let expr: &'a Expr = element.expr(key)?;
        match self.values.get(&(node, key)) {
            Some(Slot::Done(value)) => return Some(value.clone()),
            Some(Slot::InProgress) => {
                self.mark_cycle(&Entry::Prop(node, key));
                return Some(self.fallback_value(expr.fallback()));
            }
            _ => {}
        }
        self.values.insert((node, key), Slot::InProgress);
        let entry = Entry::Prop(node, key);
        self.eval_stack.push(entry.clone());
        let hits = self.cycle_hits;
        let context = Context {
            me: Some(node),
            scope: self.nodes[node].parent,
            // A pivot is measured in the element's own coordinates (FR-027), and a focus in the
            // group's content frame (feature 036).
            space: if matches!(key, PropKey::Pivot | PropKey::Focus) {
                Some(node)
            } else {
                self.nodes[node].parent
            },
            key: Some(key),
        };
        let mut outcome = self
            .run(expr, context)
            .and_then(|v| color_from_call_text(expr, key, v))
            .and_then(|v| check_type(key, v));
        self.eval_stack.pop();
        if self.cyclic.remove(&entry) || self.cycle_hits != hits {
            outcome = Err(Problem::Cycle);
        }
        let value = match outcome {
            Ok(value) => {
                let (value, clamped) = clamp(key, value);
                if clamped {
                    self.report(node, key.name(), Problem::Clamped);
                }
                value
            }
            Err(problem) => {
                if problem == Problem::Cycle {
                    self.note_cycle(node, key);
                }
                self.report(node, key.name(), problem);
                self.fallback_value(expr.fallback())
            }
        };
        self.values.insert((node, key), Slot::Done(value.clone()));
        Some(value)
    }

    /// A bound number, or `None` if the property is not bound to a number.
    pub(super) fn bound_number(&mut self, node: usize, key: PropKey) -> Option<f64> {
        if self.nodes[node].element.exprs().is_empty() {
            return None;
        }
        match self.expr_value(node, key)? {
            EvalValue::Number(n) => Some(n),
            _ => None,
        }
    }

    /// A size along one axis: an expression, else its keys, else what is stored.
    pub(super) fn dim(&mut self, node: usize, key: PropKey, stored: Option<f64>) -> Option<f64> {
        let animated = self.animated[node];
        let keyed = match key {
            PropKey::W => animated.w,
            PropKey::H => animated.h,
            _ => None,
        };
        self.bound_number(node, key).or(keyed).or(stored)
    }

    /// The transform values, with expressions applied: what geometry needs.
    pub(super) fn geom(&mut self, node: usize) -> Animated {
        let mut animated = self.animated[node];
        if self.nodes[node].element.exprs().is_empty() {
            return animated;
        }
        if let Some(v) = self.bound_number(node, PropKey::ScaleX) {
            animated.scale_x = v;
        }
        if let Some(v) = self.bound_number(node, PropKey::ScaleY) {
            animated.scale_y = v;
        }
        if let Some(v) = self.bound_number(node, PropKey::Rotation) {
            animated.rotation = v;
        }
        if let Some(EvalValue::Point(x, y)) = self.expr_value(node, PropKey::Pivot) {
            animated.pivot = Some((x, y));
        }
        animated
    }

    /// The painting values, with expressions applied.
    pub(super) fn paint(&mut self, node: usize) -> Animated {
        let mut animated = self.animated[node];
        if self.nodes[node].element.exprs().is_empty() {
            return animated;
        }
        if let Some(v) = self.bound_number(node, PropKey::Opacity) {
            animated.opacity = v;
        }
        for (slot, key) in CLIP_KEYS.into_iter().enumerate() {
            if let Some(v) = self.bound_number(node, key) {
                animated.clip[slot] = v;
            }
        }
        if let Some(v) = self.bound_number(node, PropKey::StrokeWidth) {
            animated.stroke_width = Some(v);
        }
        if let Some(EvalValue::Color(c)) = self.expr_value(node, PropKey::Fill) {
            animated.fill = Some(c);
        }
        if let Some(EvalValue::Color(c)) = self.expr_value(node, PropKey::StrokeColor) {
            animated.stroke_color = Some(c);
        }
        animated
    }

    /// Both, for emitting an element.
    pub(super) fn full(&mut self, node: usize) -> Animated {
        let mut animated = self.geom(node);
        let painted = self.paint(node);
        animated.opacity = painted.opacity;
        animated.clip = painted.clip;
        animated.stroke_width = painted.stroke_width;
        animated.fill = painted.fill;
        animated.stroke_color = painted.stroke_color;
        animated
    }

    /// What keys or expressions say about the position of the origin, per axis.
    pub(super) fn position_override(&mut self, node: usize) -> (Option<f64>, Option<f64>) {
        let animated = self.animated[node];
        if self.nodes[node].element.exprs().is_empty() {
            return (animated.x, animated.y);
        }
        if let Some(EvalValue::Point(x, y)) = self.expr_value(node, PropKey::Pos) {
            return (Some(x), Some(y));
        }
        (
            self.bound_number(node, PropKey::X).or(animated.x),
            self.bound_number(node, PropKey::Y).or(animated.y),
        )
    }

    pub(super) fn has_stored_position(&self, node: usize) -> bool {
        matches!(
            self.nodes[node].element.placement(),
            crate::model::Placement::Absolute { .. }
        )
    }

    /// The point of the element's own box that `x` and `y` place, in its own coordinates.
    /// Without an origin that is the coordinate origin, so no size is needed.
    pub(super) fn origin_offset(&mut self, node: usize) -> (f64, f64) {
        match self.nodes[node].element.transform().origin() {
            None => (0.0, 0.0),
            Some(Origin::Fraction(fx, fy)) => {
                let size = self.size(node);
                (size.x + fx.to_f64() * size.w, size.y + fy.to_f64() * size.h)
            }
            Some(Origin::Start) => self.first_node(node),
        }
    }

    fn fallback_value(&self, value: &Value) -> EvalValue {
        self.to_eval(value)
    }

    pub(super) fn to_eval(&self, value: &Value) -> EvalValue {
        match value {
            Value::Number(n) => EvalValue::Number(n.to_f64()),
            Value::Color(c) => EvalValue::Color(self.settings.resolve(c)),
            Value::Point(x, y) => EvalValue::Point(x.to_f64(), y.to_f64()),
            Value::Bool(b) => EvalValue::Bool(*b),
            Value::Str(s) => EvalValue::Str(s.clone()),
            Value::Dash(_) | Value::Shape(_) | Value::Linear(_) => EvalValue::Number(0.0),
        }
    }

    fn report(&mut self, node: usize, property: &str, problem: Problem) {
        // Not broken: the element is placed but not drawn at this moment (R-11).
        if matches!(problem, Problem::Absent(_)) {
            self.absent.insert(node);
            return;
        }
        self.diagnostics.push(Diagnostic::Expression {
            element: Some(*self.nodes[node].element.id()),
            property: property.to_string(),
            problem,
        });
    }

    /// `entry` was asked for while it was being computed: it and everything computed since
    /// are part of a cycle.
    fn mark_cycle(&mut self, entry: &Entry) {
        let from = self.eval_stack.iter().position(|e| e == entry).unwrap_or(0);
        let members: Vec<Entry> = self.eval_stack[from..].to_vec();
        for member in members {
            self.cyclic.insert(member);
        }
        match entry {
            Entry::Prop(node, key) => self.note_cycle(*node, *key),
            Entry::Var(owner, name) => {
                let label = self.var_label(*owner, name);
                if !self.expr_cycles.contains(&label) {
                    self.expr_cycles.push(label);
                }
            }
        }
    }

    fn note_cycle(&mut self, node: usize, key: PropKey) {
        let name = format!("{}.{}", self.nodes[node].element.label(), key.name());
        if !self.expr_cycles.contains(&name) {
            self.expr_cycles.push(name);
        }
    }

    pub(super) fn run(&mut self, expr: &'a Expr, context: Context) -> Result<EvalValue, Problem> {
        let mut env = ResolverEnv {
            resolver: self,
            context,
            root: Some(expr.ast()),
        };
        eval(expr.ast(), &mut env).map_err(|e| e.problem)
    }

    // ----- Text substitutions -----

    /// The text or code of an element with its `{expression}` groups replaced by their values,
    /// or `None` when it has none to replace.
    pub(super) fn shown(&mut self, node: usize) -> Option<Arc<Shown>> {
        if self.shown_done[node] {
            return self.shown.get(&node).cloned();
        }
        let element = self.nodes[node].element;
        let source = element.kind().substituted_source()?;
        let is_text = matches!(element.kind(), ElementKind::Text(_));
        if !source.contains('{') {
            self.shown_done[node] = true;
            return None;
        }
        // Reading its own size from a substitution asks for the text being made: no answer.
        if self.shown_busy.contains(&node) {
            self.cycle_hits += 1;
            return None;
        }
        self.shown_busy.insert(node);
        let context = Context {
            me: Some(node),
            scope: self.nodes[node].parent,
            space: self.nodes[node].parent,
            key: None,
        };
        let replaced = crate::markup::substitute(source, is_text, &mut |expression, format| {
            // Braces that are not an expression are just text, as in code.
            let ast = crate::expr::parse_ast_cached(expression)?;
            let outcome = {
                let mut env = ResolverEnv {
                    resolver: &mut *self,
                    context,
                    root: None,
                };
                eval(&ast, &mut env).map_err(|e| e.problem)
            };
            let formatted = outcome.and_then(|value| interp::format(&value, format));
            match formatted {
                Ok(text) => Some(text),
                Err(problem) => {
                    // Code is full of braces: only a name that is meant gets reported.
                    if is_text || !matches!(problem, Problem::Unresolved(_)) {
                        self.report(node, "text", problem);
                    }
                    None
                }
            }
        });
        self.shown_busy.remove(&node);
        self.shown_done[node] = true;
        if replaced == source {
            return None;
        }
        let shown = Arc::new(match element.kind().with_source(replaced)? {
            ElementKind::Text(text) => Shown::Text(text),
            ElementKind::Code(code) => Shown::Code(code),
            _ => return None,
        });
        self.shown.insert(node, shown.clone());
        Some(shown)
    }

    // ----- Variables -----

    pub(super) fn vars_of(&self, owner: Option<usize>) -> &'a BTreeMap<String, Variable> {
        match owner {
            Some(node) => self.nodes[node].element.vars(),
            None => self.scene.vars(),
        }
    }

    /// What a variable or a component parameter (`params.name`) holds.
    fn var_def(
        &self,
        owner: Option<usize>,
        name: &str,
    ) -> Option<(crate::model::VarType, &'a crate::model::VarValue)> {
        if let Some(param) = name.strip_prefix("params.") {
            let ElementKind::Component(component) = self.nodes[owner?].element.kind() else {
                return None;
            };
            let param = component.param(param)?;
            let crate::model::ParamValue::Scalar(value) = &param.value else {
                return None;
            };
            return Some((param.ty.scalar()?, value));
        }
        self.vars_of(owner)
            .get(name)
            .map(|variable| (variable.ty, &variable.value))
    }

    /// The value of a variable at this moment. The variable must exist.
    pub(super) fn var_value(&mut self, owner: Option<usize>, name: &str) -> EvalValue {
        match self.var_values.get(&owner).and_then(|vars| vars.get(name)) {
            Some(Slot::Done(value)) => return value.clone(),
            Some(Slot::InProgress) => {
                self.mark_cycle(&Entry::Var(owner, name.to_string()));
                return self.var_fallback(owner, name);
            }
            _ => {}
        }
        let Some((var_ty, var_value)) = self.var_def(owner, name) else {
            return EvalValue::Number(0.0);
        };
        let slots = self.var_values.entry(owner).or_default();
        slots.insert(name.to_string(), Slot::InProgress);
        let entry = Entry::Var(owner, name.to_string());
        self.eval_stack.push(entry.clone());
        let value = match var_value {
            crate::model::VarValue::Const(value) => self.to_eval(value),
            crate::model::VarValue::Keys(track) => sample(
                track,
                &self.order,
                self.moment.segment,
                self.moment.t,
                &self.settings.constants,
            )
            .map_or_else(|| self.to_eval(&var_ty.zero()), |v| self.to_eval(&v)),
            crate::model::VarValue::Expr(expr) => {
                let expr: &'a Expr = expr;
                let hits = self.cycle_hits;
                // A parameter's expression reads from outside the component.
                let scope = match owner {
                    Some(node) if name.starts_with("params.") => self.nodes[node].parent,
                    _ => owner,
                };
                let context = Context {
                    me: owner,
                    scope,
                    space: scope,
                    key: None,
                };
                let mut outcome = self.run(expr, context).and_then(|v| {
                    let fits = matches!(
                        (var_ty, &v),
                        (crate::model::VarType::Number, EvalValue::Number(_))
                            | (crate::model::VarType::Color, EvalValue::Color(_))
                            | (crate::model::VarType::Bool, EvalValue::Bool(_))
                            | (crate::model::VarType::Str, EvalValue::Str(_))
                            | (crate::model::VarType::Point, EvalValue::Point(..))
                    );
                    if fits {
                        Ok(v)
                    } else {
                        Err(Problem::Type(format!(
                            "{} is a {}, but this is a {}",
                            name,
                            var_ty.name(),
                            v.type_name()
                        )))
                    }
                });
                if self.cyclic.remove(&entry) || self.cycle_hits != hits {
                    outcome = Err(Problem::Cycle);
                }
                match outcome {
                    Ok(value) => value,
                    Err(problem) => {
                        if problem == Problem::Cycle {
                            let label = self.var_label(owner, name);
                            if !self.expr_cycles.contains(&label) {
                                self.expr_cycles.push(label);
                            }
                        }
                        self.diagnostics.push(Diagnostic::Expression {
                            element: owner.map(|n| *self.nodes[n].element.id()),
                            property: format!("vars.{name}"),
                            problem,
                        });
                        self.to_eval(expr.fallback())
                    }
                }
            }
        };
        self.eval_stack.pop();
        self.var_values
            .entry(owner)
            .or_default()
            .insert(name.to_string(), Slot::Done(value.clone()));
        value
    }

    fn var_fallback(&self, owner: Option<usize>, name: &str) -> EvalValue {
        match self.var_def(owner, name).map(|(_, value)| value) {
            Some(crate::model::VarValue::Expr(expr)) => self.to_eval(expr.fallback()),
            _ => EvalValue::Number(0.0),
        }
    }

    fn var_label(&self, owner: Option<usize>, name: &str) -> String {
        match owner {
            Some(node) if name.starts_with("params.") => {
                format!("{}.{name}", self.nodes[node].element.label())
            }
            Some(node) => format!("{}.vars.{name}", self.nodes[node].element.label()),
            None => format!("slide.vars.{name}"),
        }
    }

    // ----- Names -----

    /// The children of a group by name; `None` is the top level.
    fn children_named(&mut self, group: Option<usize>) -> Arc<HashMap<&'a str, usize>> {
        if let Some(found) = self.names.get(&group) {
            return found.clone();
        }
        let children: Vec<usize> = match group {
            Some(node) => self.nodes[node].children.clone(),
            None => (0..self.nodes.len())
                .filter(|n| self.nodes[*n].parent.is_none())
                .collect(),
        };
        let map: HashMap<&'a str, usize> = children
            .into_iter()
            .filter_map(|child| Some((self.nodes[child].element.name()?, child)))
            .collect();
        let map = Arc::new(map);
        self.names.insert(group, map.clone());
        map
    }

    // ----- Reading everything, for cycle detection -----

    /// Asks for everything that can depend on something else.
    pub(super) fn force_everything(&mut self) {
        for node in 0..self.nodes.len() {
            self.world(node);
            self.size(node);
            let keys: Vec<PropKey> = self.nodes[node].element.exprs().keys().copied().collect();
            for key in keys {
                self.expr_value(node, key);
            }
            let names: Vec<String> = self.nodes[node].element.vars().keys().cloned().collect();
            for name in names {
                self.var_value(Some(node), &name);
            }
        }
        let names: Vec<String> = self.scene.vars().keys().cloned().collect();
        for name in names {
            self.var_value(None, &name);
        }
    }

    /// The names of what closed a cycle, if anything did.
    pub(super) fn cycle_report(&self) -> Option<String> {
        if !self.expr_cycles.is_empty() {
            return Some(self.expr_cycles.join(", "));
        }
        self.cycle.as_ref().map(|ids| {
            ids.iter()
                .map(|id| {
                    self.by_id
                        .get(id)
                        .map_or_else(|| id.to_string(), |n| self.nodes[*n].element.label().into())
                })
                .collect::<Vec<_>>()
                .join(", ")
        })
    }

    // ----- Geometry readers -----

    /// Whether `node` is the transform's parent: then its own transform is the whole way.
    pub(super) fn placed_in_parent(&mut self, node: usize) -> Affine {
        let (x, y) = self.local(node);
        let animated = self.geom(node);
        let size = if animated.needs_size {
            self.size(node)
        } else {
            Bounds::default()
        };
        animated.placed(x, y, size)
    }

    fn slide_rect(&self) -> Bounds {
        let (w, h) = self.slide_size();
        Bounds::new(0.0, 0.0, w, h)
    }

    /// `scene.step`, `deck.progress` and the like (feature 022, data-model.md).
    fn progress_member(
        &mut self,
        level: Level,
        member: &str,
        args: &[EvalValue],
    ) -> Result<EvalValue, Problem> {
        let name = if level == Level::Scene {
            "scene"
        } else {
            "deck"
        };
        let unknown = || Problem::Type(format!("`{name}` has no member `{member}`"));
        if !args.is_empty() {
            return Err(unknown());
        }
        // The slide camera (feature 036).
        match (level, member) {
            (Level::Scene, "zoom") => return Ok(EvalValue::Number(self.slide_camera().zoom)),
            (Level::Scene, "focus") => {
                let (x, y) = self.slide_camera().focus;
                return Ok(EvalValue::Point(x, y));
            }
            _ => {}
        }
        let place = self.place;
        let segment = self.moment.segment;
        let segments = self.scene.segments().len();
        let (index, count) = match level {
            Level::Scene => (segment, segments),
            Level::Deck => (place.steps_before + segment, place.deck_steps),
        };
        let number = match member {
            "step" => index as f64,
            "steps" => count as f64,
            "progress" => {
                let duration = f64::from(self.scene.durations()[segment]);
                progress(index, count, self.moment.t, duration)
            }
            "scene" if level == Level::Deck => place.scene_index as f64,
            "scenes" if level == Level::Deck => place.scene_count as f64,
            _ => return Err(unknown()),
        };
        Ok(EvalValue::Number(number))
    }

    /// The room a child has along one axis (`fill`, `rel`): the parent's inside, asked for that
    /// axis only. A parent sized along it does not have to be measured, and an unsized run
    /// measures its extent across without the children that read it (feature 022).
    pub(super) fn room(&mut self, parent: Option<usize>, horizontal: bool) -> f64 {
        let Some(node) = parent else {
            let (w, h) = self.slide_size();
            return if horizontal { w } else { h };
        };
        if let ElementKind::Group(group) = self.nodes[node].element.kind() {
            let padding = self.padding_of(node, group);
            let (w, h) = self.group_dims(node, group);
            if let Some(size) = if horizontal { w } else { h } {
                return size - 2.0 * padding;
            }
            let across_a_run = match group.direction() {
                Some(Direction::Row) => !horizontal,
                Some(Direction::Column) => horizontal,
                None => false,
            };
            if across_a_run {
                return self.cross_extent(node);
            }
        }
        let rect = self.content_rect(node);
        if horizontal { rect.w } else { rect.h }
    }

    /// A group's content box (its box without padding) in its own coordinates.
    fn content_rect(&mut self, node: usize) -> Bounds {
        let ElementKind::Group(group) = self.nodes[node].element.kind() else {
            return self.size(node);
        };
        if group.direction().is_none() {
            return self.content_box(node);
        }
        let padding = self.padding_of(node, group);
        let (w, h) = self.group_dims(node, group);
        match (w, h) {
            (Some(w), Some(h)) => {
                Bounds::new(padding, padding, w - 2.0 * padding, h - 2.0 * padding)
            }
            _ => {
                let size = self.size(node);
                Bounds::new(
                    padding,
                    padding,
                    w.unwrap_or(size.w) - 2.0 * padding,
                    h.unwrap_or(size.h) - 2.0 * padding,
                )
            }
        }
    }

    fn region(&mut self, base: &EvalValue) -> Result<Region, Problem> {
        match base {
            EvalValue::Element(index) => match node_of(*index) {
                Some(node) => {
                    let rect = self.size(node);
                    let baseline = self.math_metrics(node).map(|m| rect.y + m.baseline);
                    Ok(Region {
                        rect,
                        node: Some(node),
                        baseline,
                    })
                }
                None => Ok(Region {
                    rect: self.slide_rect(),
                    node: None,
                    baseline: None,
                }),
            },
            EvalValue::Content(index) => match node_of(*index) {
                Some(node) => Ok(Region {
                    rect: self.content_rect(node),
                    node: Some(node),
                    baseline: None,
                }),
                None => Ok(Region {
                    rect: self.slide_rect(),
                    node: None,
                    baseline: None,
                }),
            },
            EvalValue::Part(node, part) => {
                let whole = self.size(*node);
                let found: Option<(Bounds, Option<f64>)> = self
                    .text_metrics(*node)
                    .and_then(|metrics: Arc<TextMetrics>| part_rect(&metrics, part));
                match found {
                    Some((rect, baseline)) => Ok(Region {
                        rect,
                        node: Some(*node),
                        baseline,
                    }),
                    None => {
                        let what = match part {
                            Part::Tag(tag) => format!("no tag \"{tag}\""),
                            Part::Lines(..) => "not those lines".to_string(),
                        };
                        let _ = whole;
                        Err(Problem::Domain(format!(
                            "{} has {what}",
                            self.nodes[*node].element.label()
                        )))
                    }
                }
            }
            other => Err(Problem::Type(format!(
                "a {} has no position or size",
                other.type_name()
            ))),
        }
    }

    /// The start and end of an open path in its own coordinates, as drawn.
    fn path_ends(&mut self, node: usize) -> ((f64, f64), (f64, f64)) {
        let ElementKind::Path(path) = self.nodes[node].element.kind() else {
            return ((0.0, 0.0), (0.0, 0.0));
        };
        if super::uses_geometry(path) {
            // Through `size`, whose slot notices a cycle of ends before it recurses.
            self.size(node);
            if let Some(geometry) = self.arrows[node].clone() {
                return (
                    (geometry.start.x, geometry.start.y),
                    (geometry.end.x, geometry.end.y),
                );
            }
        }
        let shape = self.shapes[node].clone();
        let shape = shape.as_deref().unwrap_or(path.shape());
        let nodes = shape.nodes();
        let point = |n: &crate::shape::Node| (n.x().to_f64(), n.y().to_f64());
        (point(&nodes[0]), point(&nodes[nodes.len() - 1]))
    }

    /// The position of an element's origin, in its parent's coordinates.
    fn origin_position(&mut self, node: usize) -> (f64, f64) {
        let (set_x, set_y) = self.position_override(node);
        if let (Some(x), Some(y)) = (set_x, set_y) {
            return (x, y);
        }
        let (x, y) = self.local(node);
        let (ox, oy) = if self.nodes[node].element.transform().origin().is_some() {
            self.origin_offset(node)
        } else {
            (0.0, 0.0)
        };
        (set_x.unwrap_or(x + ox), set_y.unwrap_or(y + oy))
    }

    fn stored_fill(&self, node: usize) -> Option<Color> {
        let settings = self.settings;
        let kind = self.nodes[node].element.kind();
        kind.fill()
            .and_then(Paint::color)
            .map(|c| settings.resolve(c))
    }

    fn element_member(
        &mut self,
        context: Context,
        node: usize,
        name: &str,
        args: &[EvalValue],
    ) -> Result<EvalValue, Problem> {
        let element = self.nodes[node].element;
        let none = args.is_empty();
        match (name, none) {
            ("content", true) => return Ok(EvalValue::Content(node)),
            ("vars", true) => return Ok(EvalValue::Vars(node)),
            ("params", true) if matches!(element.kind(), ElementKind::Component(_)) => {
                return Ok(EvalValue::Params(node));
            }
            ("ports", true) if matches!(element.kind(), ElementKind::Component(_)) => {
                return Ok(EvalValue::Ports(node));
            }
            ("outputs", true) if matches!(element.kind(), ElementKind::Component(_)) => {
                return Ok(EvalValue::Outputs(node, When::Now));
            }
            ("tag", false) => {
                return match args {
                    [EvalValue::Str(tag)] => Ok(EvalValue::Part(node, Part::Tag(tag.clone()))),
                    _ => Err(Problem::Type("`tag` takes a name".to_string())),
                };
            }
            ("line", false) => {
                return match args {
                    [EvalValue::Number(n)] => {
                        Ok(EvalValue::Part(node, Part::Lines(*n as u32, *n as u32)))
                    }
                    _ => Err(Problem::Type("`line` takes a number".to_string())),
                };
            }
            ("lines", false) => {
                return match args {
                    [EvalValue::Number(a), EvalValue::Number(b)] => {
                        Ok(EvalValue::Part(node, Part::Lines(*a as u32, *b as u32)))
                    }
                    _ => Err(Problem::Type("`lines` takes two numbers".to_string())),
                };
            }
            ("rotation" | "scale_x" | "scale_y" | "opacity" | "stroke_width", true) => {
                let animated = self.full(node);
                return Ok(EvalValue::Number(match name {
                    "rotation" => animated.rotation,
                    "scale_x" => animated.scale_x,
                    "scale_y" => animated.scale_y,
                    "opacity" => animated.opacity,
                    _ => animated
                        .stroke_width
                        .unwrap_or_else(|| stroke_width_of(element.kind())),
                }));
            }
            ("zoom" | "focus", true) if matches!(element.kind(), ElementKind::Group(_)) => {
                let camera = self.group_camera(node);
                return Ok(match (name, camera) {
                    ("zoom", Some(camera)) => EvalValue::Number(camera.zoom),
                    ("zoom", None) => EvalValue::Number(1.0),
                    (_, Some(camera)) => EvalValue::Point(camera.focus.0, camera.focus.1),
                    (_, None) => {
                        let (x, y) = self.size(node).center();
                        EvalValue::Point(x, y)
                    }
                });
            }
            ("clip_left" | "clip_top" | "clip_right" | "clip_bottom", true) => {
                let animated = self.full(node);
                let slot = match name {
                    "clip_left" => 0,
                    "clip_top" => 1,
                    "clip_right" => 2,
                    _ => 3,
                };
                return Ok(EvalValue::Number(animated.clip[slot]));
            }
            ("dash_offset", true) => {
                // Read on its own, not through `full`: see `resolve_kind`.
                let offset = self
                    .bound_number(node, PropKey::DashOffset)
                    .or(self.animated[node].dash_offset)
                    .or_else(|| element.kind().stroke().map(|s| s.dash_offset.to_f64()));
                return Ok(EvalValue::Number(offset.unwrap_or(0.0)));
            }
            ("fill" | "stroke_color", true) => {
                let animated = self.full(node);
                let color = if name == "fill" {
                    // A gradient has no one color, and none of its stops stands in for it (R-06).
                    if self.gradient_fill_shown(node, &animated, element) {
                        return Err(Problem::Type(format!(
                            "fill of {} is a gradient, not a color",
                            element.label()
                        )));
                    }
                    animated.fill.or_else(|| self.stored_fill(node))
                } else {
                    animated.stroke_color.or_else(|| {
                        element
                            .kind()
                            .stroke()
                            .map(|s| self.settings.resolve(&s.color))
                    })
                };
                return Ok(EvalValue::Color(
                    color.unwrap_or(Color::from_rgba8(0, 0, 0, 0)),
                ));
            }
            ("x" | "y" | "pos", true) => {
                let (x, y) = self.origin_position(node);
                let (x, y) = if self.nodes[node].parent == context.space {
                    (x, y)
                } else {
                    let to = self.space_transform(self.nodes[node].parent, context.space);
                    to.apply(x, y)
                };
                return Ok(match name {
                    "x" => EvalValue::Number(x),
                    "y" => EvalValue::Number(y),
                    _ => EvalValue::Point(x, y),
                });
            }
            _ => {}
        }
        if let ElementKind::Path(path) = element.kind()
            && !path.shape().is_closed()
            && none
            && matches!(name, "start" | "end")
        {
            // A path's start is its first node, and the end of a pinned path is a point in its
            // parent. Neither needs the other end, so one end may aim at the other.
            let (from, (x, y)) = match (name, path.end()) {
                ("start", _) => (Some(node), self.first_node(node)),
                (_, Some(end)) => (self.nodes[node].parent, self.end_point(node, end)),
                (_, None) => (Some(node), self.path_ends(node).1),
            };
            let (x, y) = self.space_transform(from, context.space).apply(x, y);
            return Ok(EvalValue::Point(x, y));
        }
        if let ElementKind::Path(path) = element.kind()
            && !path.shape().is_closed()
            && matches!(name, "at" | "tangent")
        {
            let [EvalValue::Number(t)] = args else {
                return Err(Problem::Type(format!("{name} takes one number, 0 to 1")));
            };
            let shape = self.shapes[node].clone();
            let segments = shape.as_deref().unwrap_or(path.shape()).segments();
            let (point, direction) = crate::path_end::point_along(&segments, *t)
                .ok_or_else(|| Problem::Domain("the path has no length".to_string()))?;
            let to = self.space_transform(Some(node), context.space);
            let (x, y) = to.apply(point.x, point.y);
            if name == "at" {
                return Ok(EvalValue::Point(x, y));
            }
            let (ox, oy) = to.apply(0.0, 0.0);
            let (dx, dy) = to.apply(direction.x, direction.y);
            let (dx, dy) = (dx - ox, dy - oy);
            let length = dx.hypot(dy);
            return if length > 0.0 {
                Ok(EvalValue::Point(dx / length, dy / length))
            } else {
                Err(Problem::Domain(
                    "the path has no direction here".to_string(),
                ))
            };
        }
        // A child of a group, when the name is not a member.
        if let ElementKind::Group(_) | ElementKind::Component(_) = element.kind()
            && none
            && let Some(&child) = self.children_named(Some(node)).get(name)
        {
            return Ok(EvalValue::Element(child));
        }
        // A child an animated component has at other moments only (R-11).
        if let ElementKind::Component(component) = element.kind()
            && none
            && component
                .bake
                .as_ref()
                .is_some_and(|bake| bake.has_child_named(name))
        {
            return Err(Problem::Absent(name.to_string()));
        }
        self.box_member(context, &EvalValue::Element(node), name, args)
    }

    /// Members that read a box: sizes, edges, anchors, `point`.
    fn box_member(
        &mut self,
        context: Context,
        base: &EvalValue,
        name: &str,
        args: &[EvalValue],
    ) -> Result<EvalValue, Problem> {
        let region = self.region(base)?;
        let (w, h) = (region.rect.w, region.rect.h);
        match (name, args.len()) {
            ("w", 0) => return Ok(EvalValue::Number(w)),
            ("h", 0) => return Ok(EvalValue::Number(h)),
            // Like `h`, it follows from the content alone, so a formula's own position may
            // read it: `r.y = t.tag("x").baseline - r.ascent`.
            ("ascent", 0) => {
                let formula = matches!(base, EvalValue::Element(_)) && region.baseline.is_some();
                return match region.baseline {
                    Some(baseline) if formula => Ok(EvalValue::Number(baseline - region.rect.y)),
                    _ => Err(Problem::Domain(
                        "only a math element has an ascent".to_string(),
                    )),
                };
            }
            _ => {}
        }
        let to = self.space_transform(region.node, context.space);
        let rect = region.rect;
        let corner = |fx: f64, fy: f64| to.apply(rect.x + fx * rect.w, rect.y + fy * rect.h);
        let point = |(x, y): (f64, f64)| EvalValue::Point(x, y);
        if args.is_empty()
            && let Some((_, side)) = SIDES.iter().find(|(n, _)| *n == name)
        {
            return Ok(EvalValue::Number(side(to.apply_bounds(rect))));
        }
        match (name, args) {
            ("pos", []) => Ok(point(corner(0.0, 0.0))),
            ("point", [EvalValue::Number(fx), EvalValue::Number(fy)]) => {
                Ok(point(corner(*fx, *fy)))
            }
            ("edge_toward", [EvalValue::Point(fx, fy), EvalValue::Number(gap)]) => {
                let ellipse = matches!(
                    base,
                    EvalValue::Element(i)
                        if node_of(*i).is_some_and(|n| matches!(
                            self.nodes[n].element.kind(),
                            ElementKind::Ellipse(_)
                        ))
                );
                let into = kurbo::Affine::from(to);
                let outline =
                    crate::path_end::Outline::of_box(rect.x, rect.y, rect.w, rect.h, ellipse, into);
                let center = into * kurbo::Point::new(rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
                crate::path_end::clip_toward(&outline, center, kurbo::Point::new(*fx, *fy), *gap)
                    .map(|p| EvalValue::Point(p.x, p.y))
                    .ok_or_else(|| {
                        Problem::Domain("edge_toward needs a point outside the shape".to_string())
                    })
            }
            ("baseline", []) => match region.baseline {
                Some(baseline) => Ok(EvalValue::Number(to.apply(rect.x, baseline).1)),
                None => Err(Problem::Domain(
                    "only a tag or a math element has a baseline".to_string(),
                )),
            },
            (anchor, []) => ANCHORS
                .iter()
                .find(|(n, _, _)| *n == anchor)
                .map(|(_, fx, fy)| point(corner(*fx, *fy)))
                .ok_or_else(|| Problem::Unresolved(anchor.to_string())),
            (other, _) => Err(Problem::Unresolved(other.to_string())),
        }
    }
}

fn stroke_width_of(kind: &ElementKind) -> f64 {
    kind.stroke().map_or(0.0, |s| s.width.to_f64())
}

/// A bound value must be what its property holds.
/// A function's `#rrggbb[aa]` text result is a color where the property is a color (feature
/// 021). Only a whole expression that is a call gets this; text elsewhere stays text.
fn color_from_call_text(expr: &Expr, key: PropKey, value: EvalValue) -> Result<EvalValue, Problem> {
    let is_call = matches!(
        &expr.ast().node,
        crate::expr::Node::Call(callee, _) if crate::expr::interp::is_external_call(callee).is_some()
    );
    match value {
        EvalValue::Str(text)
            if is_call && key.value_type() == ValueType::Color && text.starts_with('#') =>
        {
            crate::color::Color::parse(&text)
                .map(EvalValue::Color)
                .map_err(|_| {
                    Problem::Type(format!("`{text}` is not a color; use #rrggbb or #rrggbbaa"))
                })
        }
        other => Ok(other),
    }
}

fn check_type(key: PropKey, value: EvalValue) -> Result<EvalValue, Problem> {
    let (want, fits) = match key.value_type() {
        ValueType::Number => ("number", matches!(value, EvalValue::Number(_))),
        ValueType::Color => ("color", matches!(value, EvalValue::Color(_))),
        ValueType::Point => ("point", matches!(value, EvalValue::Point(..))),
    };
    if fits {
        Ok(value)
    } else {
        Err(Problem::Type(format!(
            "{} is a {want}, but this is a {}",
            key.name(),
            value.type_name()
        )))
    }
}

const CLIP_KEYS: [PropKey; 4] = [
    PropKey::ClipLeft,
    PropKey::ClipTop,
    PropKey::ClipRight,
    PropKey::ClipBottom,
];

struct ResolverEnv<'r, 'a, M: Measurer> {
    resolver: &'r mut Resolver<'a, M>,
    context: Context,
    /// The root of the expression being evaluated, for call ordinals. `None` for text
    /// substitutions, which can't call functions (FR-011a).
    root: Option<&'r crate::expr::Ast>,
}

/// Reads for element views, through the same slots as expressions.
struct ResolverReader<'r, 'a, M: Measurer> {
    resolver: &'r mut Resolver<'a, M>,
    context: Context,
}

impl<M: Measurer> super::Reader for ResolverReader<'_, '_, M> {
    fn member(
        &mut self,
        element: usize,
        member: &str,
        args: &[EvalValue],
    ) -> Result<EvalValue, Problem> {
        // What a function can ask of any element besides what expressions read.
        if args.is_empty() && matches!(member, "name" | "visible") {
            let r = &*self.resolver;
            return Ok(match (node_of(element), member) {
                (Some(node), "name") => EvalValue::Str(r.nodes[node].element.label().to_string()),
                (Some(node), _) => EvalValue::Bool(r.alive[node]),
                (None, "name") => EvalValue::Str("slide".to_string()),
                (None, _) => EvalValue::Bool(true),
            });
        }
        let mut env = ResolverEnv {
            resolver: &mut *self.resolver,
            context: self.context,
            root: None,
        };
        env.member(&EvalValue::Element(element), member, args)
    }

    fn children(&mut self, element: usize) -> Result<Vec<super::ChildInfo>, Problem> {
        let r = &mut *self.resolver;
        let nodes: Vec<usize> = match node_of(element) {
            Some(node) => r.nodes[node].children.clone(),
            None => (0..r.nodes.len())
                .filter(|n| r.nodes[*n].parent.is_none())
                .collect(),
        };
        Ok(nodes
            .into_iter()
            .map(|node| super::ChildInfo {
                index: index_of(Some(node)),
                id: *r.nodes[node].element.id(),
                name: r.nodes[node].element.label().to_string(),
                visible: r.alive[node],
            })
            .collect())
    }

    fn id(&self, element: usize) -> Option<crate::ids::ElementId> {
        node_of(element).map(|node| *self.resolver.nodes[node].element.id())
    }

    fn index_of(&self, id: Option<&crate::ids::ElementId>) -> Option<usize> {
        match id {
            None => Some(SLIDE),
            Some(id) => self
                .resolver
                .by_id
                .get(id)
                .map(|node| index_of(Some(*node))),
        }
    }
}

impl<'a, M: Measurer> Env for ResolverEnv<'_, 'a, M> {
    fn name(&mut self, name: &str) -> Result<EvalValue, Problem> {
        let context = self.context;
        let r = &mut *self.resolver;
        match name {
            "self" => return Ok(EvalValue::Element(index_of(context.me))),
            "parent" => {
                let parent = context.me.and_then(|n| r.nodes[n].parent);
                return Ok(EvalValue::Element(index_of(parent)));
            }
            "slide" => return Ok(EvalValue::Element(SLIDE)),
            "ids" => return Ok(EvalValue::Ids),
            "scene" => return Ok(EvalValue::Progress(Level::Scene)),
            "deck" => return Ok(EvalValue::Progress(Level::Deck)),
            "fill" => {
                let axis = match context.key {
                    Some(PropKey::W) => "w",
                    Some(PropKey::H) => "h",
                    _ => return Err(Problem::Type(SHORT_FORM_MESSAGE.to_string())),
                };
                let parent = context.me.and_then(|n| r.nodes[n].parent);
                return Ok(EvalValue::Number(r.room(parent, axis == "w")));
            }
            _ => {}
        }
        // `params` is the enclosing component's parameters.
        if name == "params" {
            let mut at = context.scope;
            while let Some(node) = at {
                if matches!(r.nodes[node].element.kind(), ElementKind::Component(_)) {
                    return Ok(EvalValue::Params(node));
                }
                at = r.nodes[node].parent;
            }
        }
        // Variables, then children, of each enclosing group, outward to the slide. Names stop
        // at a component: its inside does not see the slide around it.
        let mut scope = context.scope;
        loop {
            if r.vars_of(scope).contains_key(name) {
                return Ok(r.var_value(scope, name));
            }
            if let Some(&child) = r.children_named(scope).get(name) {
                return Ok(EvalValue::Element(child));
            }
            match scope {
                None => break,
                Some(group)
                    if matches!(r.nodes[group].element.kind(), ElementKind::Component(_)) =>
                {
                    break;
                }
                Some(group) => scope = r.nodes[group].parent,
            }
        }
        if let Some((_, constant)) = r.settings.constants.iter().find(|(n, _)| n == name) {
            return Ok(r.to_eval(&constant.to_value()));
        }
        Err(Problem::Unresolved(name.to_string()))
    }

    fn call(
        &mut self,
        name: &str,
        args: &[EvalValue],
        node: &crate::expr::Ast,
    ) -> Result<EvalValue, Problem> {
        let missing = || Problem::MissingFunction(name.to_string());
        let (Some(root), Some(entry)) = (self.root, self.resolver.eval_stack.last().cloned())
        else {
            // A text substitution: braces in code that look like a call stay text.
            return Err(Problem::Unresolved(name.to_string()));
        };
        let ordinal = crate::expr::interp::call_ordinal(root, node).ok_or_else(missing)?;
        let r = &*self.resolver;
        let owner = match &entry {
            Entry::Prop(index, key) => super::SiteOwner::Prop(*r.nodes[*index].element.id(), *key),
            Entry::Var(owner, var) => {
                super::SiteOwner::Var(owner.map(|n| *r.nodes[n].element.id()), var.clone())
            }
        };
        let site = super::CallSite { owner, ordinal };
        let calls = self.resolver.calls;
        let moment = self.resolver.moment;
        let context = self.context;
        let mut reader = ResolverReader {
            resolver: &mut *self.resolver,
            context,
        };
        let result = calls.call(&site, name, args, moment, &mut reader);
        if matches!(result, Err(Problem::Cycle)) {
            self.resolver.mark_cycle(&entry);
        }
        result
    }

    fn member(
        &mut self,
        base: &EvalValue,
        member: &str,
        args: &[EvalValue],
    ) -> Result<EvalValue, Problem> {
        let context = self.context;
        let r = &mut *self.resolver;
        match base {
            EvalValue::Element(index) => match node_of(*index) {
                Some(node) => r.element_member(context, node, member, args),
                None => match (member, args.is_empty()) {
                    ("vars", true) => Ok(EvalValue::Vars(SLIDE)),
                    ("content", true) => Ok(EvalValue::Content(SLIDE)),
                    _ => {
                        if args.is_empty()
                            && let Some(&child) = r.children_named(None).get(member)
                        {
                            return Ok(EvalValue::Element(child));
                        }
                        r.box_member(context, base, member, args)
                    }
                },
            },
            EvalValue::Vars(index) => {
                let owner = node_of(*index);
                if args.is_empty() && r.vars_of(owner).contains_key(member) {
                    Ok(r.var_value(owner, member))
                } else {
                    Err(Problem::Unresolved(member.to_string()))
                }
            }
            EvalValue::Params(index) => {
                let node = node_of(*index).expect("parameters belong to a component");
                let ElementKind::Component(component) = r.nodes[node].element.kind() else {
                    return Err(Problem::Unresolved(member.to_string()));
                };
                match component.param(member).map(|p| &p.value) {
                    Some(crate::model::ParamValue::Scalar(_)) if args.is_empty() => {
                        Ok(r.var_value(Some(node), &format!("params.{member}")))
                    }
                    Some(crate::model::ParamValue::List(_)) => Err(Problem::Type(
                        "Lists are not readable from expressions".to_string(),
                    )),
                    _ => Err(Problem::Unresolved(member.to_string())),
                }
            }
            EvalValue::Ports(index) => {
                let node = node_of(*index).expect("ports belong to a component");
                let ElementKind::Component(component) = r.nodes[node].element.kind() else {
                    return Err(Problem::Unresolved(member.to_string()));
                };
                let component: &'a crate::model::Component = component;
                let Some(port) = component.ports.iter().find(|p| p.name == member) else {
                    return Err(Problem::Unresolved(member.to_string()));
                };
                match &port.at {
                    crate::model::PortAt::Point { at: (x, y) } => {
                        let to = r.space_transform(Some(node), context.space);
                        let (x, y) = to.apply(x.to_f64(), y.to_f64());
                        Ok(EvalValue::Point(x, y))
                    }
                    crate::model::PortAt::Anchor { child, anchor } => {
                        let mut at = node;
                        for step in child {
                            at = *r
                                .children_named(Some(at))
                                .get(step.as_str())
                                .ok_or_else(|| Problem::Unresolved(step.clone()))?;
                        }
                        let base = EvalValue::Element(index_of(Some(at)));
                        r.anchored(context, &base, *anchor)
                    }
                }
            }
            EvalValue::Outputs(index, when) => r.outputs_member(*index, *when, member, args),
            EvalValue::Content(_) | EvalValue::Part(..) => {
                r.box_member(context, base, member, args)
            }
            EvalValue::Progress(level) => r.progress_member(*level, member, args),
            EvalValue::Ids => {
                let found = crate::ids::ElementId::parse(member)
                    .ok()
                    .and_then(|id| r.by_id.get(&id).copied());
                match found {
                    Some(node) if args.is_empty() => Ok(EvalValue::Element(index_of(Some(node)))),
                    _ => Err(Problem::Unresolved(member.to_string())),
                }
            }
            other => Err(Problem::Type(format!(
                "a {} has no `{member}`",
                other.type_name()
            ))),
        }
    }
}

/// The value of a bound property at a moment: what its expression gives, or its fallback when
/// it fails. `None` when the element does not bind `key`. Used to write fallbacks (R-11).
pub fn evaluate_binding<M: Measurer>(
    scene: &crate::model::Scene,
    settings: &crate::model::Settings,
    segment: usize,
    t: f64,
    measurer: &M,
    id: &crate::ids::ElementId,
    key: PropKey,
) -> Option<Value> {
    evaluate_binding_with(
        scene,
        settings,
        segment,
        t,
        measurer,
        &super::NoCalls,
        &super::Place::alone(scene),
        id,
        key,
    )
}

/// `evaluate_binding` with the functions expressions may call.
#[allow(clippy::too_many_arguments)]
pub fn evaluate_binding_with<M: Measurer>(
    scene: &crate::model::Scene,
    settings: &crate::model::Settings,
    segment: usize,
    t: f64,
    measurer: &M,
    calls: &dyn super::Calls,
    place: &super::Place,
    id: &crate::ids::ElementId,
    key: PropKey,
) -> Option<Value> {
    let moment = super::Moment {
        segment: segment.min(scene.segments().len() - 1),
        t,
    };
    let materialized = crate::component::materialize_scene(scene, moment.segment, moment.t);
    let scene: &crate::model::Scene = &materialized;
    let mut resolver = Resolver::new(scene, settings, measurer, calls, moment, *place);
    let node = *resolver.by_id.get(id)?;
    let value = resolver.expr_value(node, key)?;
    Some(match value {
        EvalValue::Number(n) => Value::Number(crate::coord::Ratio::from_f64(n).ok()?),
        EvalValue::Color(c) => Value::Color(crate::color::ColorRef::Literal(c)),
        EvalValue::Point(x, y) => Value::Point(
            crate::coord::Coord::from_f64(x).ok()?,
            crate::coord::Coord::from_f64(y).ok()?,
        ),
        _ => return None,
    })
}

pub(super) fn to_value(value: EvalValue) -> Option<Value> {
    Some(match value {
        EvalValue::Number(n) => Value::Number(crate::coord::Ratio::from_f64(n).ok()?),
        EvalValue::Color(c) => Value::Color(crate::color::ColorRef::Literal(c)),
        EvalValue::Point(x, y) => Value::Point(
            crate::coord::Coord::from_f64(x).ok()?,
            crate::coord::Coord::from_f64(y).ok()?,
        ),
        EvalValue::Bool(b) => Value::Bool(b),
        EvalValue::Str(s) => Value::Str(s),
        _ => return None,
    })
}

/// How far through `count` steps playback is: 0 on the first, 1 at the end of the last, and
/// moving during a step that animates. `index` counts from 0; `t` and `duration` are the time
/// in the current step and its length, in milliseconds.
fn progress(index: usize, count: usize, t: f64, duration: f64) -> f64 {
    if count <= 1 {
        return 1.0;
    }
    let last = (count - 1) as f64;
    if index == 0 || duration <= 0.0 {
        return index as f64 / last;
    }
    (index as f64 - 1.0 + (t / duration).min(1.0)) / last
}
