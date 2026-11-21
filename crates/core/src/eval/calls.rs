//! The call interface of feature 021: expressions may call functions the host provides
//! (Python functions in the editor, baked results in Play and the player). Core knows only
//! these traits, so it stays free of Python and WASM-safe.

use crate::expr::{EvalValue, Problem};
use crate::ids::ElementId;
use crate::track::PropKey;
use serde::{Deserialize, Serialize};

/// A moment in a scene: a segment's position and milliseconds into it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Moment {
    pub segment: usize,
    pub t: f64,
}

/// What owns the expression a call sits in. Ids, not arena indices, so a site means the same
/// thing in the editor and in the player.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SiteOwner {
    Prop(ElementId, PropKey),
    /// A variable: its group (`None` is the slide) and name.
    Var(Option<ElementId>, String),
}

/// One call in an expression: its owner and its index among the external calls of the
/// expression, in a pre-order walk.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CallSite {
    pub owner: SiteOwner,
    pub ordinal: u16,
}

/// A child of an element as a function sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChildInfo {
    pub index: usize,
    pub id: ElementId,
    pub name: String,
    /// Alive and visible at the moment.
    pub visible: bool,
}

/// Reads through the resolver, for element views. Reads share the resolver's slots, so
/// reading what is being computed is a cycle exactly as it is in an expression.
pub trait Reader {
    /// The value of `member` (with `args`) of `element`, as an expression reads it.
    fn member(
        &mut self,
        element: usize,
        member: &str,
        args: &[EvalValue],
    ) -> Result<EvalValue, Problem>;
    /// The children of `element`, in order.
    fn children(&mut self, element: usize) -> Result<Vec<ChildInfo>, Problem>;
    fn id(&self, element: usize) -> Option<ElementId>;
    /// The element with this id in the scene being evaluated, if it is there. `None` asks for
    /// the slide.
    fn index_of(&self, id: Option<&ElementId>) -> Option<usize>;
}

/// The functions an expression can call.
pub trait Calls {
    fn call(
        &self,
        site: &CallSite,
        name: &str,
        args: &[EvalValue],
        moment: Moment,
        reader: &mut dyn Reader,
    ) -> Result<EvalValue, Problem>;

    /// Whether `name` is registered. Type checking at bind time asks this.
    fn has(&self, name: &str) -> bool;

    /// Where `name` was registered (`"prologue"` or `"console"`), if the host knows.
    fn origin(&self, _name: &str) -> Option<String> {
        None
    }

    /// Changes whenever the set of functions or any function's definition changes, so the
    /// session knows to evaluate again and to drop baked scenes.
    fn generation(&self) -> u64 {
        0
    }

    /// Called with `true` before a bake and `false` after it. Hosts that cache may lift
    /// their limits meanwhile.
    fn bake_scope(&self, _active: bool) {}
}

/// No functions: every call is a missing function. Used by cycle checks and op validation.
pub struct NoCalls;

impl Calls for NoCalls {
    fn call(
        &self,
        _: &CallSite,
        name: &str,
        _: &[EvalValue],
        _: Moment,
        _: &mut dyn Reader,
    ) -> Result<EvalValue, Problem> {
        Err(Problem::MissingFunction(name.to_string()))
    }

    fn has(&self, _: &str) -> bool {
        false
    }
}
