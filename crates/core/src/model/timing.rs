//! Timing.

use super::*;

/// The span between two cues, or a scene's start or end.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Segment {
    pub(crate) id: SegmentId,
    /// The name of the cue closing this segment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) cue: Option<String>,
    /// A length of its own, in milliseconds, so it can end after its latest key (a pause).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) min_ms: Option<u32>,
}

impl Segment {
    pub fn new(id: SegmentId, cue: Option<String>) -> Segment {
        Segment {
            id,
            cue,
            min_ms: None,
        }
    }

    /// The segment with a length of its own.
    pub fn with_min_ms(mut self, min_ms: Option<u32>) -> Segment {
        self.min_ms = min_ms;
        self
    }

    pub fn min_ms(&self) -> Option<u32> {
        self.min_ms
    }

    pub fn id(&self) -> &SegmentId {
        &self.id
    }
    pub fn cue(&self) -> Option<&str> {
        self.cue.as_deref()
    }
}

/// The segments an element exists in. An open end reaches the scene's edge.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lifetime {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<SegmentId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<SegmentId>,
}

impl Lifetime {
    pub fn is_always(&self) -> bool {
        self.from.is_none() && self.to.is_none()
    }
}
