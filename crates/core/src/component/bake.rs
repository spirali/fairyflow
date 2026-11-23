//! The stored output of an animated component (research R-06, R-07). T055 fills in the runs; for
//! now a bake is its list of per-segment entries.

use serde::{Deserialize, Serialize};

/// One entry per scene segment.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BakeSegment {}

/// The generated output over time. Present exactly when the component is animated.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ComponentBake {
    pub segments: Vec<BakeSegment>,
}
