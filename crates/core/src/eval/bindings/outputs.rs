//! Component outputs: `s.outputs.theta`, `.previous`, `.at_end(..)`, and a parameter's carry.

use super::{Context, Diagnostic, EvalValue, Expr, Measurer, Problem, Resolver, When, node_of};
use crate::model::ElementKind;

impl<'a, M: Measurer> Resolver<'a, M> {
    /// A parameter's carry at this moment: what it reads from the earlier segments' outputs of
    /// `node`, when there is something to read and it has the parameter's type. Nothing to read
    /// is not a problem; any other failure is reported and the parameter's own value stands.
    pub(in crate::eval) fn carry_value(
        &mut self,
        node: usize,
        param: &str,
        ty: crate::model::VarType,
        expr: &'a Expr,
    ) -> Option<EvalValue> {
        let scope = self.nodes[node].parent;
        let context = Context {
            me: Some(node),
            scope,
            space: scope,
            key: None,
        };
        let outcome = self.run(expr, context).and_then(|v| {
            let fits = matches!(
                (ty, &v),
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
                    "{param} is a {}, but its carry gives a {}",
                    ty.name(),
                    v.type_name()
                )))
            }
        });
        match outcome {
            Ok(value) => Some(value),
            Err(Problem::Absent(_)) => None,
            Err(problem) => {
                self.diagnostics.push(Diagnostic::Expression {
                    element: Some(*self.nodes[node].element.id()),
                    property: format!("params.{param}.carry"),
                    problem,
                });
                None
            }
        }
    }

    /// `s.outputs.name`, `s.outputs.previous.name` and `s.outputs.at_end(2).name`: the values the
    /// component's generator reported, read from stored data only (feature 035).
    pub(super) fn outputs_member(
        &mut self,
        index: usize,
        when: When,
        member: &str,
        args: &[EvalValue],
    ) -> Result<EvalValue, Problem> {
        let node = node_of(index).expect("outputs belong to a component");
        if when == When::Now && args.is_empty() && member == "previous" {
            return Ok(EvalValue::Outputs(index, When::Previous));
        }
        if when == When::Now && member == "at_end" {
            let segments = self.scene.segments();
            let at = match args {
                [EvalValue::Number(n)] => {
                    if n.fract() != 0.0 || *n < 1.0 {
                        return Err(Problem::Type("segments count from 1 here".to_string()));
                    }
                    (*n as usize <= segments.len()).then(|| *n as usize - 1)
                }
                [EvalValue::Str(cue)] => Some(
                    segments
                        .iter()
                        .position(|s| s.cue() == Some(cue.as_str()))
                        .ok_or_else(|| Problem::Unresolved(cue.clone()))?,
                ),
                _ => {
                    return Err(Problem::Type(
                        "`at_end` takes a segment number or a cue".to_string(),
                    ));
                }
            };
            return match at {
                Some(at) => Ok(EvalValue::Outputs(index, When::End(at))),
                None => Err(Problem::Absent("at_end".to_string())),
            };
        }
        if !args.is_empty() {
            return Err(Problem::Unresolved(member.to_string()));
        }
        let element = self.nodes[node].element;
        let ElementKind::Component(component) = element.kind() else {
            return Err(Problem::Unresolved(member.to_string()));
        };
        let found = match when {
            When::Now => component.outputs.iter().find(|v| v.name == member).cloned(),
            When::Previous | When::End(_) => {
                let segment = match when {
                    When::Previous => self.moment.segment.checked_sub(1),
                    When::End(at) => Some(at),
                    When::Now => unreachable!(),
                };
                let Some(segment) = segment else {
                    return Err(Problem::Absent(format!("outputs.{member}")));
                };
                if !self.alive_in(node, segment) {
                    return Err(Problem::Absent(format!("outputs.{member}")));
                }
                let end = f64::from(self.scene.durations()[segment]);
                let values = match crate::component::materialize_output(element, segment, end) {
                    Some(output) => output.into_owned().values,
                    None => component.outputs.clone(),
                };
                values.into_iter().find(|v| v.name == member)
            }
        };
        match found {
            Some(found) => Ok(self.to_eval(&found.value)),
            None if when == When::Now => Err(Problem::Unresolved(member.to_string())),
            None => Err(Problem::Absent(format!("outputs.{member}"))),
        }
    }

    /// Whether `node` and its ancestors exist in segment `segment`.
    pub(super) fn alive_in(&self, node: usize, segment: usize) -> bool {
        let mut at = Some(node);
        while let Some(n) = at {
            let (first, last) = self.scene.lifetime_range(self.nodes[n].element.lifetime());
            if !(first..=last).contains(&segment) {
                return false;
            }
            at = self.nodes[n].parent;
        }
        true
    }
}
