//! Path.

use super::*;

/// A Bézier path: the one element kind for lines, arrows and free shapes (feature 012). Its
/// nodes are in the element's own coordinates. An open path may have a head at each end. A path
/// with `end` set is *pinned*: its body is mapped between its start and its end by the
/// similarity that takes the stored first and last nodes onto them (research R-02).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Path {
    pub(crate) shape: Shape,
    /// Like the stroke and the heads, derived from the element's style link, so not part of
    /// the file.
    #[serde(skip)]
    pub(crate) fill: Option<ColorRef>,
    #[serde(skip)]
    pub(crate) stroke: Option<Stroke>,
    #[serde(skip)]
    pub(crate) start_head: Head,
    #[serde(skip)]
    pub(crate) end_head: Head,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) end: Option<PathEnd>,
    /// Whether the path was made as an arrow, which gives it the `arrow` built-in style. Set
    /// when the path is created and never changed (research R-06).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) arrow: bool,
}

impl Path {
    pub fn new(shape: Shape, fill: impl Into<Option<ColorRef>>, stroke: Option<Stroke>) -> Path {
        Path {
            shape,
            fill: fill.into(),
            stroke,
            start_head: Head::none(),
            end_head: Head::none(),
            end: None,
            arrow: false,
        }
    }

    /// Whether the path was made as an arrow.
    pub fn is_arrow(&self) -> bool {
        self.arrow
    }

    /// The same path as an arrow, as the arrow tool and `Arrow()` make.
    pub fn as_arrow(mut self) -> Path {
        self.arrow = true;
        self
    }

    /// A two-node path from the origin to `(dx, dy)`, as the line tool and `Line()` make.
    pub fn line((dx, dy): (Coord, Coord), stroke: Stroke) -> Path {
        let shape = Shape::new(
            vec![
                crate::shape::Node::corner(Coord::ZERO, Coord::ZERO),
                crate::shape::Node::corner(dx, dy),
            ],
            false,
        );
        Path::new(shape, None::<ColorRef>, Some(stroke))
    }

    /// A pinned path with heads, as the arrow tool and `Arrow()` make: `body` in the chord
    /// frame, its start at the element's placement and its end at `end`.
    pub fn arrow(
        end: PathEnd,
        body: Shape,
        stroke: Stroke,
        start_head: Head,
        end_head: Head,
    ) -> Path {
        Path {
            start_head,
            end_head,
            end: Some(end),
            arrow: true,
            ..Path::new(body, None::<ColorRef>, Some(stroke))
        }
    }

    pub fn with_heads(mut self, start: Head, end: Head) -> Path {
        self.start_head = start;
        self.end_head = end;
        self
    }

    pub fn with_end(mut self, end: Option<PathEnd>) -> Path {
        self.end = end;
        self
    }

    pub fn start_head(&self) -> Head {
        self.start_head
    }
    pub fn end_head(&self) -> Head {
        self.end_head
    }
    pub fn end(&self) -> Option<&PathEnd> {
        self.end.as_ref()
    }
    pub fn set_end(&mut self, end: Option<PathEnd>) {
        self.end = end;
    }
    pub fn set_shape(&mut self, shape: Shape) {
        self.shape = shape;
    }

    /// Whether the body is mapped between a start and an end (research R-02).
    pub fn is_pinned(&self) -> bool {
        self.end.is_some()
    }

    /// Whether any head is drawn: only open paths draw them.
    pub fn shows_heads(&self) -> bool {
        !self.shape.is_closed() && (self.start_head.is_shown() || self.end_head.is_shown())
    }

    pub fn shape(&self) -> &Shape {
        &self.shape
    }
    pub fn fill(&self) -> Option<&ColorRef> {
        self.fill.as_ref()
    }
    pub fn stroke(&self) -> Option<&Stroke> {
        self.stroke.as_ref()
    }

    pub(super) fn validate(&self) -> Result<(), OpError> {
        self.shape.validate()?;
        check_stroke(self.stroke.as_ref())?;
        check(self.start_head.size > Coord::ZERO && self.end_head.size > Coord::ZERO)?;
        let heads = self.start_head.is_shown() || self.end_head.is_shown();
        if heads && self.stroke.is_none() {
            return Err(OpError::HeadsNeedStroke);
        }
        if self.end.is_some() {
            let nodes = self.shape.nodes();
            let (first, last) = (&nodes[0], &nodes[nodes.len() - 1]);
            if self.shape.is_closed() || (first.x(), first.y()) == (last.x(), last.y()) {
                return Err(OpError::InvalidGeometry);
            }
        }
        Ok(())
    }
}
