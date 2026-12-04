//! Wipes: an element revealed or hidden along one direction, written as clip keys (feature 032).

use super::fades::{FadeSide, life_segments, near, segment_end_without};
use super::*;

/// The four clip properties, in the order left, top, right, bottom.
pub const CLIP_PROPERTIES: [Property; 4] = [
    Property::ClipLeft,
    Property::ClipTop,
    Property::ClipRight,
    Property::ClipBottom,
];

/// The way the moving edge of a wipe travels; the centre directions open from or close to the
/// middle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WipeDirection {
    Right,
    Left,
    Down,
    Up,
    CenterX,
    CenterY,
    Center,
}

impl WipeDirection {
    pub const ALL: [WipeDirection; 7] = [
        WipeDirection::Right,
        WipeDirection::Left,
        WipeDirection::Down,
        WipeDirection::Up,
        WipeDirection::CenterX,
        WipeDirection::CenterY,
        WipeDirection::Center,
    ];

    /// The direction with this console name, as `name()` gives it.
    pub fn parse(name: &str) -> Option<WipeDirection> {
        WipeDirection::ALL.into_iter().find(|d| d.name() == name)
    }

    pub fn name(self) -> &'static str {
        match self {
            WipeDirection::Right => "right",
            WipeDirection::Left => "left",
            WipeDirection::Down => "down",
            WipeDirection::Up => "up",
            WipeDirection::CenterX => "center-x",
            WipeDirection::CenterY => "center-y",
            WipeDirection::Center => "center",
        }
    }

    /// The clip properties a wipe in or out keys, each with the value at which that side hides
    /// the element: 1 for an edge, 0.5 for a side that meets its opposite in the middle.
    pub fn sides(self, side: FadeSide) -> Vec<(Property, f64)> {
        use Property::{ClipBottom, ClipLeft, ClipRight, ClipTop};
        let (in_side, out_side) = match self {
            WipeDirection::Right => ((ClipRight, 1.0), (ClipLeft, 1.0)),
            WipeDirection::Left => ((ClipLeft, 1.0), (ClipRight, 1.0)),
            WipeDirection::Down => ((ClipBottom, 1.0), (ClipTop, 1.0)),
            WipeDirection::Up => ((ClipTop, 1.0), (ClipBottom, 1.0)),
            WipeDirection::CenterX => {
                return vec![(ClipLeft, 0.5), (ClipRight, 0.5)];
            }
            WipeDirection::CenterY => {
                return vec![(ClipTop, 0.5), (ClipBottom, 0.5)];
            }
            WipeDirection::Center => {
                return CLIP_PROPERTIES.into_iter().map(|p| (p, 0.5)).collect();
            }
        };
        vec![if side == FadeSide::In {
            in_side
        } else {
            out_side
        }]
    }
}

/// A wipe read back from clip keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WipeState {
    None,
    /// The direction and its length in milliseconds.
    Wipe(WipeDirection, u32),
    /// The clip is animated in another way around that end.
    Custom,
}

/// What a clip side shows at rest: its static value.
fn rest(element: &Element, property: Property) -> Value {
    super::static_value(element, property)
}

fn key(seg: SegmentId, at: u32, v: Value, ease: Ease) -> Key {
    Key { seg, at, v, ease }
}

/// The keys of a wipe in from the start of `segment`: each side from hidden to its rest value.
pub(super) fn wipe_in_tracks(
    element: &Element,
    segment: &SegmentId,
    direction: WipeDirection,
    ms: u32,
    ease: Ease,
) -> Vec<(Property, Track)> {
    direction
        .sides(FadeSide::In)
        .into_iter()
        .map(|(property, hidden)| {
            let hidden = Value::Number(Ratio::from_f64(hidden).unwrap_or(Ratio::ONE));
            (
                property,
                vec![
                    key(*segment, 0, hidden, ease),
                    key(*segment, ms, rest(element, property), ease),
                ],
            )
        })
        .collect()
}

/// Positions in clip tracks: which key of which property.
type KeyPositions = Vec<(Property, usize)>;

/// A wipe found in a segment: its direction, length and the keys it is made of.
type Found = (WipeDirection, u32, KeyPositions);

/// A clip key of an element in one segment, with its position in its track.
struct Placed {
    property: Property,
    position: usize,
    key: Key,
}

fn clip_keys_in(element: &Element, segment: SegmentId) -> Vec<Placed> {
    let mut found = Vec::new();
    for property in CLIP_PROPERTIES {
        if let Some(track) = element.track(property) {
            for (position, k) in track.iter().enumerate() {
                if k.seg == segment {
                    found.push(Placed {
                        property,
                        position,
                        key: k.clone(),
                    });
                }
            }
        }
    }
    found
}

/// The wipe of one side whose keys are at the start (in) or end (out) of the clip keys in a
/// segment: its direction, length and the keys it is made of.
fn find_wipe(element: &Element, keys: &[Placed], side: FadeSide) -> Option<Found> {
    // Directions keying more sides first, so a wipe from the centre is not read as one of its
    // two-sided parts.
    const BY_SIDES: [WipeDirection; 7] = [
        WipeDirection::Center,
        WipeDirection::CenterX,
        WipeDirection::CenterY,
        WipeDirection::Right,
        WipeDirection::Left,
        WipeDirection::Down,
        WipeDirection::Up,
    ];
    'directions: for direction in BY_SIDES {
        let mut length: Option<u32> = None;
        let mut used = Vec::new();
        for (property, hidden) in direction.sides(side) {
            let own: Vec<&Placed> = keys.iter().filter(|p| p.property == property).collect();
            let pair = match side {
                FadeSide::In => own.get(..2),
                FadeSide::Out => own.len().checked_sub(2).and_then(|n| own.get(n..)),
            };
            let Some([a, b]) = pair else {
                continue 'directions;
            };
            let at_rest = |v: &Value| {
                near(v, rest(element, property).as_number().unwrap_or(0.0))
                    || (side == FadeSide::In && near(v, 0.0))
            };
            let (first, second) = (&a.key, &b.key);
            let fits = match side {
                FadeSide::In => {
                    first.at == 0 && second.at > 0 && near(&first.v, hidden) && at_rest(&second.v)
                }
                FadeSide::Out => {
                    second.at > first.at && at_rest(&first.v) && near(&second.v, hidden)
                }
            };
            let ms = second.at - first.at;
            if !fits || length.is_some_and(|l| l != ms) {
                continue 'directions;
            }
            length = Some(ms);
            used.push((property, a.position));
            used.push((property, b.position));
        }
        if let Some(ms) = length {
            return Some((direction, ms, used));
        }
    }
    None
}

/// The segment a wipe on this side lives in, and its position.
fn wipe_segment(scene: &Scene, element: &Element, side: FadeSide) -> Option<(usize, SegmentId)> {
    let (first, last) = life_segments(scene, element);
    let index = if side == FadeSide::In { first } else { last };
    scene.segments().get(index).map(|s| (index, *s.id()))
}

/// Which keys at this end of the element's life are not the other side's wipe, and the wipe
/// this side has among them.
fn wipe_at(
    scene: &Scene,
    element: &Element,
    side: FadeSide,
) -> Option<(Option<Found>, KeyPositions)> {
    let (_, segment) = wipe_segment(scene, element, side)?;
    let keys = clip_keys_in(element, segment);
    let mut remaining: Vec<(Property, usize)> =
        keys.iter().map(|p| (p.property, p.position)).collect();
    // The other side's wipe, alone in a one-segment life, is not a custom animation of this one.
    let (first, last) = life_segments(scene, element);
    if first == last {
        let other = if side == FadeSide::In {
            FadeSide::Out
        } else {
            FadeSide::In
        };
        if let Some((_, _, used)) = find_wipe(element, &keys, other) {
            remaining.retain(|r| !used.contains(r));
        }
    }
    let keys: Vec<Placed> = keys
        .into_iter()
        .filter(|p| remaining.contains(&(p.property, p.position)))
        .collect();
    Some((find_wipe(element, &keys, side), remaining))
}

/// What an element's wipe in or out is now.
pub fn wipe_state(scene: &Scene, element: &Element, side: FadeSide) -> WipeState {
    let Some((found, remaining)) = wipe_at(scene, element, side) else {
        return WipeState::None;
    };
    match found {
        Some((direction, ms, used)) if used.len() == remaining.len() => {
            WipeState::Wipe(direction, ms)
        }
        _ if remaining.is_empty() => WipeState::None,
        _ => WipeState::Custom,
    }
}

/// The ops that set or remove an element's wipe in or out, as clip keys. A wipe out ends at the
/// segment's length without this element's clip keys, and at least the wipe's length. Other
/// clip keys are kept; a clip animated in another way at that end is refused.
pub fn set_wipe(
    scene: &Scene,
    element: &Element,
    side: FadeSide,
    wipe: Option<(WipeDirection, u32)>,
    settings: &Settings,
) -> Result<Vec<Op>, OpError> {
    let member = if side == FadeSide::In {
        "wipe_in"
    } else {
        "wipe_out"
    };
    if wipe_state(scene, element, side) == WipeState::Custom {
        return Err(OpError::InvalidValue {
            member,
            reason: "clip is animated otherwise; edit its keys".to_string(),
        });
    }
    let mut tracks: Vec<(Property, Track)> = CLIP_PROPERTIES
        .into_iter()
        .map(|p| (p, element.track(p).map(<[Key]>::to_vec).unwrap_or_default()))
        .collect();
    let mut touched: Vec<Property> = Vec::new();
    if let Some((Some((_, _, used)), _)) = wipe_at(scene, element, side) {
        let mut used = used;
        // Remove from the back so earlier positions stay valid.
        used.sort_by_key(|a| std::cmp::Reverse(a.1));
        for (property, position) in used {
            if let Some((_, track)) = tracks.iter_mut().find(|(p, _)| *p == property) {
                track.remove(position);
                if !touched.contains(&property) {
                    touched.push(property);
                }
            }
        }
    }
    if let Some((direction, ms)) = wipe.filter(|(_, ms)| *ms > 0) {
        let (_, segment) = wipe_segment(scene, element, side).ok_or(OpError::IndexOutOfRange)?;
        let ease = settings.transition_ease;
        for (property, hidden) in direction.sides(side) {
            let hidden = Value::Number(Ratio::from_f64(hidden).unwrap_or(Ratio::ONE));
            let resting = rest(element, property);
            let new_keys = match side {
                FadeSide::In => [
                    key(segment, 0, hidden, ease),
                    key(segment, ms, resting, ease),
                ],
                FadeSide::Out => {
                    let end =
                        segment_end_without(scene, element, segment, &CLIP_PROPERTIES).max(ms);
                    [
                        key(segment, end - ms, resting, ease),
                        key(segment, end, hidden, ease),
                    ]
                }
            };
            if let Some((_, track)) = tracks.iter_mut().find(|(p, _)| *p == property) {
                track.extend(new_keys);
                if !touched.contains(&property) {
                    touched.push(property);
                }
            }
        }
    }
    let order = scene.segment_order();
    let mut ops = Vec::new();
    for (property, mut track) in tracks {
        if !touched.contains(&property) {
            continue;
        }
        track.sort_by_key(|k| (order.get(&k.seg).copied().unwrap_or(usize::MAX), k.at));
        track.dedup_by(|a, b| a.seg == b.seg && a.at == b.at);
        ops.push(Op::SetTrack {
            scene: scene.id().clone(),
            id: *element.id(),
            property,
            track,
        });
    }
    Ok(ops)
}

/// The ops that reveal (`show`) or hide an element along `direction` from `at_ms` for `ms` in
/// one segment: keys at both moments, replacing keys at exactly those times and keeping the
/// rest. A track holds its first key's value before it, so a reveal also hides the element
/// before `at_ms`.
#[allow(clippy::too_many_arguments)]
pub fn reveal_keys(
    scene: &Scene,
    element: &Element,
    segment_index: usize,
    at_ms: u32,
    ms: u32,
    direction: WipeDirection,
    show: bool,
    ease: Ease,
) -> Result<Vec<Op>, OpError> {
    let segment = *scene
        .segments()
        .get(segment_index)
        .ok_or(OpError::IndexOutOfRange)?
        .id();
    let side = if show { FadeSide::In } else { FadeSide::Out };
    let order = scene.segment_order();
    let mut ops = Vec::new();
    for (property, hidden) in direction.sides(side) {
        let hidden = Value::Number(Ratio::from_f64(hidden).unwrap_or(Ratio::ONE));
        let resting = rest(element, property);
        let (from, to) = if show {
            (hidden, resting)
        } else {
            (resting, hidden)
        };
        let end = at_ms + ms;
        let mut track: Track = element
            .track(property)
            .map(<[Key]>::to_vec)
            .unwrap_or_default();
        track.retain(|k| !(k.seg == segment && (k.at == at_ms || k.at == end)));
        track.push(key(segment, at_ms, from, ease));
        track.push(key(segment, end, to, ease));
        track.sort_by_key(|k| (order.get(&k.seg).copied().unwrap_or(usize::MAX), k.at));
        ops.push(Op::SetTrack {
            scene: scene.id().clone(),
            id: *element.id(),
            property,
            track,
        });
    }
    Ok(ops)
}
