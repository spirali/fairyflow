//! Kind.

use super::*;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ElementKind {
    Rect(Rect),
    Ellipse(Ellipse),
    Text(Text),
    Code(Code),
    Math(Math),
    Image(Image),
    Group(Group),
    Path(Path),
    Component(Component),
}

/// How the size of an element kind is decided (feature 024).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SizeMode {
    /// Always stored: rectangle, ellipse and component.
    Fixed,
    /// Stored or automatic: image and group.
    Optional,
    /// Measured from the content: text, code and math.
    FromContent,
}

impl ElementKind {
    /// The stored width and height of a kind that has a size, `None` for an automatic axis;
    /// `None` for a kind without one (feature 024).
    pub fn size(&self) -> Option<(Option<Coord>, Option<Coord>)> {
        Some(match self {
            ElementKind::Rect(r) => (Some(r.w), Some(r.h)),
            ElementKind::Ellipse(e) => (Some(e.w), Some(e.h)),
            ElementKind::Image(i) => (i.w, i.h),
            ElementKind::Group(g) => (g.w(), g.h()),
            ElementKind::Component(c) => (Some(c.w), Some(c.h)),
            _ => return None,
        })
    }

    /// This kind with another width and height, everything else kept. `None` for a kind without
    /// a size, or an automatic (`None`) axis on a kind whose size cannot be automatic.
    pub fn with_size(&self, w: Option<Coord>, h: Option<Coord>) -> Option<ElementKind> {
        Some(match self {
            ElementKind::Rect(r) => ElementKind::Rect(r.clone().with_size((w?, h?))),
            ElementKind::Ellipse(e) => ElementKind::Ellipse(e.clone().with_size((w?, h?))),
            ElementKind::Image(i) => {
                let mut image = i.clone();
                (image.w, image.h) = (w, h);
                ElementKind::Image(image)
            }
            ElementKind::Group(g) => ElementKind::Group(g.clone().with_size(w, h)),
            ElementKind::Component(c) => {
                let mut component = c.clone();
                (component.w, component.h) = (w?, h?);
                ElementKind::Component(component)
            }
            _ => return None,
        })
    }

    /// `with_size`, saying why when it cannot: an automatic axis on a kind that has to have a
    /// size, or a kind without one.
    pub fn with_size_checked(
        &self,
        member: &'static str,
        w: Option<Coord>,
        h: Option<Coord>,
    ) -> Result<ElementKind, OpError> {
        if self.size().is_none() {
            return Err(OpError::InvalidValue {
                member,
                reason: format!("a {}'s size comes from its content", self.name()),
            });
        }
        self.with_size(w, h)
            .ok_or_else(|| OpError::automatic_size(member, self.name()))
    }

    /// The fill and stroke of a rectangle, ellipse or path, each `None` when it has none;
    /// `None` for a kind that is not painted.
    pub fn paint(&self) -> Option<(Option<&ColorRef>, Option<&Stroke>)> {
        match self {
            ElementKind::Rect(r) => Some((r.fill.as_ref(), r.stroke.as_ref())),
            ElementKind::Ellipse(e) => Some((e.fill.as_ref(), e.stroke.as_ref())),
            ElementKind::Path(p) => Some((p.fill.as_ref(), p.stroke.as_ref())),
            _ => None,
        }
    }

    /// `paint`, to change in place.
    pub(crate) fn paint_mut(&mut self) -> Option<(&mut Option<ColorRef>, &mut Option<Stroke>)> {
        match self {
            ElementKind::Rect(r) => Some((&mut r.fill, &mut r.stroke)),
            ElementKind::Ellipse(e) => Some((&mut e.fill, &mut e.stroke)),
            ElementKind::Path(p) => Some((&mut p.fill, &mut p.stroke)),
            _ => None,
        }
    }

    /// The fill of a rectangle, ellipse or path; `None` for no fill or a kind without one.
    pub fn fill(&self) -> Option<&ColorRef> {
        self.paint()?.0
    }

    /// This kind with another fill, everything else kept; `None` for a kind without a fill.
    pub fn with_fill(&self, fill: Option<ColorRef>) -> Option<ElementKind> {
        let mut kind = self.clone();
        *kind.paint_mut()?.0 = fill;
        Some(kind)
    }

    /// The stroke of a rectangle, ellipse or path; `None` for no stroke or a kind without one.
    pub fn stroke(&self) -> Option<&Stroke> {
        self.paint()?.1
    }

    /// This kind with another stroke, everything else kept (a path keeps its heads, end and
    /// shape); `None` for a kind without a stroke.
    pub fn with_stroke(&self, stroke: Option<Stroke>) -> Option<ElementKind> {
        let mut kind = self.clone();
        *kind.paint_mut()?.1 = stroke;
        Some(kind)
    }

    /// How the size of this kind is decided, `None` for a kind without a size member.
    pub fn size_mode(&self) -> Option<SizeMode> {
        match self {
            ElementKind::Rect(_) | ElementKind::Ellipse(_) | ElementKind::Component(_) => {
                Some(SizeMode::Fixed)
            }
            ElementKind::Image(_) | ElementKind::Group(_) => Some(SizeMode::Optional),
            ElementKind::Text(_) | ElementKind::Code(_) | ElementKind::Math(_) => {
                Some(SizeMode::FromContent)
            }
            ElementKind::Path(_) => None,
        }
    }

    /// The style of a text, code or math element.
    pub fn text_style(&self) -> Option<&TextStyle> {
        match self {
            ElementKind::Text(t) => Some(&t.style),
            ElementKind::Code(c) => Some(&c.style),
            ElementKind::Math(m) => Some(&m.style),
            _ => None,
        }
    }

    /// `text_style`, to change in place.
    pub(crate) fn text_style_mut(&mut self) -> Option<&mut TextStyle> {
        match self {
            ElementKind::Text(t) => Some(&mut t.style),
            ElementKind::Code(c) => Some(&mut c.style),
            ElementKind::Math(m) => Some(&mut m.style),
            _ => None,
        }
    }

    /// Whether this is a path pinned between a start and an end point (an arrow).
    pub fn is_pinned_path(&self) -> bool {
        matches!(self, ElementKind::Path(p) if p.is_pinned())
    }

    /// The markup of a text element or the source of a code or math element.
    pub fn source(&self) -> Option<&str> {
        match self {
            ElementKind::Text(t) => Some(t.markup()),
            ElementKind::Code(c) => Some(c.source()),
            ElementKind::Math(m) => Some(&m.source),
            _ => None,
        }
    }

    /// The source in which `{expression}` groups are replaced by values: that of text and code.
    /// A formula's braces are Typst's own, so it has none.
    pub(crate) fn substituted_source(&self) -> Option<&str> {
        match self {
            ElementKind::Math(_) => None,
            _ => self.source(),
        }
    }

    /// This kind with other markup or source, everything else kept; `None` for a kind
    /// without one.
    pub fn with_source(&self, source: impl Into<String>) -> Option<ElementKind> {
        match self {
            ElementKind::Text(t) => Some(ElementKind::Text(t.with_markup(source))),
            ElementKind::Code(c) => Some(ElementKind::Code(c.with_source(source))),
            ElementKind::Math(m) => Some(ElementKind::Math(m.with_source(source))),
            _ => None,
        }
    }

    /// What the author calls the element: a group with a direction is a row or a column.
    pub fn shown_name(&self) -> &'static str {
        match self {
            ElementKind::Group(group) => match group.direction() {
                Some(Direction::Row) => "row",
                Some(Direction::Column) => "column",
                None => "group",
            },
            other => other.name(),
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            ElementKind::Rect(_) => "rect",
            ElementKind::Ellipse(_) => "ellipse",
            ElementKind::Text(_) => "text",
            ElementKind::Code(_) => "code",
            ElementKind::Math(_) => "math",
            ElementKind::Image(_) => "image",
            ElementKind::Group(_) => "group",
            ElementKind::Path(_) => "path",
            ElementKind::Component(_) => "component",
        }
    }

    /// The prefix of IDs given to elements of this kind.
    pub fn id_prefix(&self) -> &'static str {
        match self {
            ElementKind::Image(_) => "img",
            ElementKind::Group(group) => match group.direction {
                Some(Direction::Row) => "row",
                Some(Direction::Column) => "column",
                None => "group",
            },
            other => other.name(),
        }
    }

    /// Whether this is a group with a direction, which lays out its children.
    pub fn lays_out(&self) -> bool {
        matches!(
            self,
            ElementKind::Group(Group {
                direction: Some(_),
                ..
            })
        )
    }

    pub fn can_have_children(&self) -> bool {
        matches!(self, ElementKind::Group(_) | ElementKind::Component(_))
    }

    pub(crate) fn validate(&self) -> Result<(), OpError> {
        match self {
            ElementKind::Rect(kind) => kind.validate(),
            ElementKind::Ellipse(kind) => kind.validate(),
            ElementKind::Text(kind) => kind.validate(),
            ElementKind::Code(kind) => kind.validate(),
            ElementKind::Math(kind) => kind.validate(),
            ElementKind::Image(kind) => kind.validate(),
            ElementKind::Group(kind) => kind.validate(),
            ElementKind::Path(kind) => kind.validate(),
            ElementKind::Component(kind) => kind.validate(),
        }
    }
}
