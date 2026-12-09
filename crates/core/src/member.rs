//! The one table of editable members (feature 024, FR-010): which element kinds have each,
//! whether it can be keyed, bound to an expression or left automatic, and how far one step
//! of a drag or arrow key moves it. The panel, the console and the property types read it.

use crate::model::ElementKind;
use crate::track::{PropKey, Property};

/// A set of element kinds, as bits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KindSet(u16);

impl KindSet {
    pub const NONE: KindSet = KindSet(0);
    pub const RECT: KindSet = KindSet(1);
    pub const ELLIPSE: KindSet = KindSet(1 << 1);
    pub const TEXT: KindSet = KindSet(1 << 2);
    pub const CODE: KindSet = KindSet(1 << 3);
    pub const IMAGE: KindSet = KindSet(1 << 4);
    pub const GROUP: KindSet = KindSet(1 << 5);
    pub const PATH: KindSet = KindSet(1 << 6);
    pub const COMPONENT: KindSet = KindSet(1 << 7);
    pub const MATH: KindSet = KindSet(1 << 8);
    pub const ALL: KindSet = KindSet(0x1ff);
    /// Rectangle, ellipse and path: the kinds with a fill and a stroke.
    pub const SHAPES: KindSet = KindSet(Self::RECT.0 | Self::ELLIPSE.0 | Self::PATH.0);
    /// The kinds with a size member: `w` and `h` (FR-010a).
    pub const SIZED: KindSet =
        KindSet(Self::RECT.0 | Self::ELLIPSE.0 | Self::IMAGE.0 | Self::GROUP.0 | Self::COMPONENT.0);
    /// The sized kinds whose size may be automatic.
    pub const AUTOMATIC_SIZE: KindSet = KindSet(Self::IMAGE.0 | Self::GROUP.0);

    pub const fn is_subset_of(self, other: KindSet) -> bool {
        self.0 & !other.0 == 0
    }

    /// The names of the kinds in the set, as `ElementKind::name` gives them.
    pub fn names(self) -> Vec<&'static str> {
        [
            (Self::RECT, "rect"),
            (Self::ELLIPSE, "ellipse"),
            (Self::TEXT, "text"),
            (Self::CODE, "code"),
            (Self::IMAGE, "image"),
            (Self::GROUP, "group"),
            (Self::PATH, "path"),
            (Self::COMPONENT, "component"),
            (Self::MATH, "math"),
        ]
        .into_iter()
        .filter(|(set, _)| self.0 & set.0 != 0)
        .map(|(_, name)| name)
        .collect()
    }

    pub fn contains(self, kind: &ElementKind) -> bool {
        self.0 & Self::of(kind).0 != 0
    }

    fn of(kind: &ElementKind) -> KindSet {
        match kind {
            ElementKind::Rect(_) => Self::RECT,
            ElementKind::Ellipse(_) => Self::ELLIPSE,
            ElementKind::Text(_) => Self::TEXT,
            ElementKind::Code(_) => Self::CODE,
            ElementKind::Image(_) => Self::IMAGE,
            ElementKind::Group(_) => Self::GROUP,
            ElementKind::Path(_) => Self::PATH,
            ElementKind::Component(_) => Self::COMPONENT,
            ElementKind::Math(_) => Self::MATH,
        }
    }
}

/// The type of value a member holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemberType {
    Number,
    /// A length that may be a number of pixels or a fraction of the slide.
    Length,
    Color,
    Point,
    Shape,
    /// A list of dash and gap lengths.
    Dash,
    /// One of a fixed set of names.
    Choice,
    /// On or off.
    Bool,
}

/// One editable member.
#[derive(Debug, Clone, Copy)]
pub struct MemberSpec {
    /// The console and panel name; unique.
    pub name: &'static str,
    /// The expression binding key, if an expression can drive it.
    pub key: Option<PropKey>,
    /// The keyable property, set exactly when the member can be keyed.
    pub property: Option<Property>,
    pub ty: MemberType,
    /// The kinds that have the member.
    pub kinds: KindSet,
    /// Whether an expression may drive it.
    pub bindable: bool,
    /// The kinds for which the member may be automatic (`None`); a subset of `kinds`.
    pub automatic: KindSet,
    /// How far one drag or arrow-key step moves it.
    pub step: f64,
}

const fn member(
    name: &'static str,
    key: Option<PropKey>,
    property: Option<Property>,
    ty: MemberType,
    kinds: KindSet,
    automatic: KindSet,
    step: f64,
) -> MemberSpec {
    MemberSpec {
        name,
        key,
        property,
        ty,
        kinds,
        bindable: key.is_some(),
        automatic,
        step,
    }
}

use KindSet as K;
use MemberType as T;

/// Every member that has an expression key or a keyable property, plus `line_cap` and
/// `zoom_clip`, which have neither but belong with the other stroke and zoom members.
pub const MEMBERS: &[MemberSpec] = &[
    member(
        "x",
        Some(PropKey::X),
        Some(Property::X),
        T::Number,
        K::ALL,
        K::NONE,
        1.0,
    ),
    member(
        "y",
        Some(PropKey::Y),
        Some(Property::Y),
        T::Number,
        K::ALL,
        K::NONE,
        1.0,
    ),
    member(
        "scale_x",
        Some(PropKey::ScaleX),
        Some(Property::ScaleX),
        T::Number,
        K::ALL,
        K::NONE,
        0.01,
    ),
    member(
        "scale_y",
        Some(PropKey::ScaleY),
        Some(Property::ScaleY),
        T::Number,
        K::ALL,
        K::NONE,
        0.01,
    ),
    member(
        "rotation",
        Some(PropKey::Rotation),
        Some(Property::Rotation),
        T::Number,
        K::ALL,
        K::NONE,
        1.0,
    ),
    member(
        "opacity",
        Some(PropKey::Opacity),
        Some(Property::Opacity),
        T::Number,
        K::ALL,
        K::NONE,
        0.01,
    ),
    member(
        "clip_left",
        Some(PropKey::ClipLeft),
        Some(Property::ClipLeft),
        T::Number,
        K::ALL,
        K::NONE,
        0.01,
    ),
    member(
        "clip_top",
        Some(PropKey::ClipTop),
        Some(Property::ClipTop),
        T::Number,
        K::ALL,
        K::NONE,
        0.01,
    ),
    member(
        "clip_right",
        Some(PropKey::ClipRight),
        Some(Property::ClipRight),
        T::Number,
        K::ALL,
        K::NONE,
        0.01,
    ),
    member(
        "clip_bottom",
        Some(PropKey::ClipBottom),
        Some(Property::ClipBottom),
        T::Number,
        K::ALL,
        K::NONE,
        0.01,
    ),
    member(
        "fill",
        Some(PropKey::Fill),
        Some(Property::Fill),
        T::Color,
        K::SHAPES,
        K::NONE,
        1.0,
    ),
    member(
        "stroke_color",
        Some(PropKey::StrokeColor),
        Some(Property::StrokeColor),
        T::Color,
        K::SHAPES,
        K::NONE,
        1.0,
    ),
    member(
        "stroke_width",
        Some(PropKey::StrokeWidth),
        Some(Property::StrokeWidth),
        T::Number,
        K::SHAPES,
        K::NONE,
        1.0,
    ),
    member(
        "dash",
        None,
        Some(Property::Dash),
        T::Dash,
        K::SHAPES,
        K::NONE,
        1.0,
    ),
    member(
        "dash_offset",
        Some(PropKey::DashOffset),
        Some(Property::DashOffset),
        T::Number,
        K::SHAPES,
        K::NONE,
        1.0,
    ),
    member("line_cap", None, None, T::Choice, K::SHAPES, K::NONE, 1.0),
    // `end_x`, `end_y` and `end` need a pinned path; `applies_to` checks that besides `kinds`.
    member(
        "end_x",
        Some(PropKey::EndX),
        Some(Property::EndX),
        T::Number,
        K::PATH,
        K::NONE,
        1.0,
    ),
    member(
        "end_y",
        Some(PropKey::EndY),
        Some(Property::EndY),
        T::Number,
        K::PATH,
        K::NONE,
        1.0,
    ),
    member(
        "w",
        Some(PropKey::W),
        Some(Property::W),
        T::Length,
        K::SIZED,
        K::AUTOMATIC_SIZE,
        1.0,
    ),
    member(
        "h",
        Some(PropKey::H),
        Some(Property::H),
        T::Length,
        K::SIZED,
        K::AUTOMATIC_SIZE,
        1.0,
    ),
    member(
        "align_x",
        Some(PropKey::AlignX),
        Some(Property::AlignX),
        T::Number,
        K::GROUP,
        K::NONE,
        0.01,
    ),
    member(
        "align_y",
        Some(PropKey::AlignY),
        Some(Property::AlignY),
        T::Number,
        K::GROUP,
        K::NONE,
        0.01,
    ),
    member(
        "gap",
        Some(PropKey::Gap),
        None,
        T::Number,
        K::GROUP,
        K::NONE,
        1.0,
    ),
    member(
        "padding",
        Some(PropKey::Padding),
        None,
        T::Number,
        K::GROUP,
        K::NONE,
        1.0,
    ),
    member(
        "pos",
        Some(PropKey::Pos),
        None,
        T::Point,
        K::ALL,
        K::NONE,
        1.0,
    ),
    member(
        "end",
        Some(PropKey::End),
        None,
        T::Point,
        K::PATH,
        K::NONE,
        1.0,
    ),
    member(
        "pivot",
        Some(PropKey::Pivot),
        None,
        T::Point,
        K::ALL,
        K::NONE,
        1.0,
    ),
    member(
        "shape",
        None,
        Some(Property::Shape),
        T::Shape,
        K::PATH,
        K::NONE,
        1.0,
    ),
    // Free groups, rows and columns share the group kind (feature 036).
    member(
        "zoom",
        Some(PropKey::Zoom),
        Some(Property::Zoom),
        T::Number,
        K::GROUP,
        K::NONE,
        0.1,
    ),
    member(
        "focus",
        Some(PropKey::Focus),
        Some(Property::Focus),
        T::Point,
        K::GROUP,
        K::NONE,
        1.0,
    ),
    member("zoom_clip", None, None, T::Bool, K::GROUP, K::NONE, 1.0),
];

/// The member with this name.
pub fn by_name(name: &str) -> Option<&'static MemberSpec> {
    MEMBERS.iter().find(|m| m.name == name)
}

/// The member an expression key names.
pub fn by_key(key: PropKey) -> &'static MemberSpec {
    MEMBERS
        .iter()
        .find(|m| m.key == Some(key))
        .expect("every PropKey has a member")
}

/// The member a keyable property names.
pub fn by_property(property: Property) -> &'static MemberSpec {
    MEMBERS
        .iter()
        .find(|m| m.property == Some(property))
        .expect("every Property has a member")
}

impl MemberSpec {
    /// Whether an element of this kind has the member. The end members also need a pinned path.
    pub fn applies_to(&self, kind: &ElementKind) -> bool {
        if !self.kinds.contains(kind) {
            return false;
        }
        match (self.key, self.property) {
            (Some(PropKey::EndX | PropKey::EndY | PropKey::End), _) => kind.is_pinned_path(),
            _ => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn names_are_unique() {
        let names: HashSet<_> = MEMBERS.iter().map(|m| m.name).collect();
        assert_eq!(names.len(), MEMBERS.len());
    }

    #[test]
    fn keyable_means_has_a_property_and_automatic_is_within_kinds() {
        for m in MEMBERS {
            assert!(m.automatic.is_subset_of(m.kinds), "{}", m.name);
            assert_eq!(m.bindable, m.key.is_some(), "{}", m.name);
        }
    }

    #[test]
    fn every_key_and_property_has_exactly_one_member() {
        for key in PropKey::ALL {
            let n = MEMBERS.iter().filter(|m| m.key == Some(key)).count();
            assert_eq!(n, 1, "{key:?}");
        }
        for property in Property::ALL {
            let n = MEMBERS
                .iter()
                .filter(|m| m.property == Some(property))
                .count();
            assert_eq!(n, 1, "{property:?}");
        }
    }

    #[test]
    fn size_members_cover_the_five_sized_kinds() {
        let w = by_name("w").unwrap();
        assert_eq!(w.kinds, KindSet::SIZED);
        assert_eq!(w.property, Some(Property::W));
        assert_eq!(w.automatic, KindSet::AUTOMATIC_SIZE);
    }
}
