//! Fades.

use super::*;

/// The keys that fade an element in over `fade_ms` from the start of a segment.
pub(super) fn fade_in_track(segment: &SegmentId, fade_ms: u32, ease: Ease) -> Track {
    vec![
        Key {
            seg: segment.clone(),
            at: 0,
            v: Value::Number(Ratio::ZERO),
            ease,
        },
        Key {
            seg: segment.clone(),
            at: fade_ms,
            v: Value::Number(Ratio::ONE),
            ease,
        },
    ]
}

/// Which end of an element's life a fade belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FadeSide {
    In,
    Out,
}

/// A fade read back from opacity keys (feature 009, research R-07).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FadeState {
    None,
    /// Its length in milliseconds.
    Ms(u32),
    /// Opacity is animated in another way around that end.
    Custom,
}

/// The segment positions an element is born in and dies at the end of.
pub(super) fn life_segments(scene: &Scene, element: &Element) -> (usize, usize) {
    scene.lifetime_range(element.lifetime())
}

/// The element's opacity keys in one segment, with their positions in the track.
pub(super) fn opacity_keys_in(scene: &Scene, element: &Element, index: usize) -> Vec<(usize, Key)> {
    let Some(segment) = scene.segments().get(index).map(|s| s.id().clone()) else {
        return Vec::new();
    };
    element
        .track(Property::Opacity)
        .map(|track| {
            track
                .iter()
                .enumerate()
                .filter(|(_, k)| k.seg == segment)
                .map(|(i, k)| (i, k.clone()))
                .collect()
        })
        .unwrap_or_default()
}

pub(super) fn near(value: &Value, target: f64) -> bool {
    value.as_number().is_some_and(|v| (v - target).abs() < 1e-4)
}

/// The keys of a fade-in or fade-out, if the element has one, as track positions.
pub(super) fn fade_keys(scene: &Scene, element: &Element, side: FadeSide) -> Option<[usize; 2]> {
    let opacity = element.transform().opacity().to_f64();
    let shown = |v: &Value| near(v, opacity) || near(v, 1.0);
    let (first, last) = life_segments(scene, element);
    match side {
        FadeSide::In => match opacity_keys_in(scene, element, first).as_slice() {
            [(a, ka), (b, kb), ..]
                if ka.at == 0 && near(&ka.v, 0.0) && shown(&kb.v) && kb.at > 0 =>
            {
                Some([*a, *b])
            }
            _ => None,
        },
        FadeSide::Out => {
            let keys = opacity_keys_in(scene, element, last);
            let fade_in = if first == last {
                fade_keys(scene, element, FadeSide::In)
            } else {
                None
            };
            match keys.as_slice() {
                [.., (a, ka), (b, kb)]
                    if shown(&ka.v)
                        && near(&kb.v, 0.0)
                        && kb.at > ka.at
                        && fade_in.is_none_or(|f| !f.contains(a)) =>
                {
                    Some([*a, *b])
                }
                _ => None,
            }
        }
    }
}

/// What an element's fade-in or fade-out is now.
pub fn fade_state(scene: &Scene, element: &Element, side: FadeSide) -> FadeState {
    if let Some([a, b]) = fade_keys(scene, element, side) {
        let track = element.track(Property::Opacity).unwrap_or_default();
        return FadeState::Ms(track[b].at - track[a].at);
    }
    let (first, last) = life_segments(scene, element);
    let index = if side == FadeSide::In { first } else { last };
    let mut keys = opacity_keys_in(scene, element, index);
    // The other side's fade, alone in a one-segment life, is not a custom animation of this one.
    let other = match side {
        FadeSide::In => FadeSide::Out,
        FadeSide::Out => FadeSide::In,
    };
    if first == last
        && let Some(found) = fade_keys(scene, element, other)
    {
        keys.retain(|(i, _)| !found.contains(i));
    }
    if keys.is_empty() {
        FadeState::None
    } else {
        FadeState::Custom
    }
}

/// The ops that set or remove an element's fade-in or fade-out, as opacity keys. A fade-out ends
/// at the segment's length without this element's opacity keys in it, and at least the fade's
/// length (research R-07). Other opacity keys are kept.
pub fn set_fade(
    scene: &Scene,
    element: &Element,
    side: FadeSide,
    ms: Option<u32>,
    defaults: &Defaults,
) -> Result<Vec<Op>, OpError> {
    if fade_state(scene, element, side) == FadeState::Custom {
        return Err(OpError::InvalidBinding(
            "opacity is animated otherwise; edit its keys".to_string(),
        ));
    }
    let mut track: Track = element
        .track(Property::Opacity)
        .map(<[Key]>::to_vec)
        .unwrap_or_default();
    if let Some([a, b]) = fade_keys(scene, element, side) {
        track.remove(b);
        track.remove(a);
    }
    if let Some(ms) = ms.filter(|ms| *ms > 0) {
        let (first, last) = life_segments(scene, element);
        let index = if side == FadeSide::In { first } else { last };
        let segment = scene
            .segments()
            .get(index)
            .ok_or(OpError::IndexOutOfRange)?
            .id()
            .clone();
        let opacity = Value::Number(element.transform().opacity());
        let key = |at: u32, v: Value, ease: Ease| Key {
            seg: segment.clone(),
            at,
            v,
            ease,
        };
        match side {
            FadeSide::In => {
                track.push(key(0, Value::Number(Ratio::ZERO), defaults.transition_ease));
                track.push(key(ms, opacity, defaults.transition_ease));
            }
            FadeSide::Out => {
                let mut end = 0u32;
                scene.walk(&mut |e| {
                    for (property, keys) in e.tracks() {
                        if e.id() == element.id() && *property == Property::Opacity {
                            continue;
                        }
                        for k in keys.iter().filter(|k| k.seg == segment) {
                            end = end.max(k.at);
                        }
                    }
                });
                let end = end.max(ms);
                track.push(key(end - ms, opacity, defaults.transition_ease));
                track.push(key(
                    end,
                    Value::Number(Ratio::ZERO),
                    defaults.transition_ease,
                ));
            }
        }
        let order = scene.segment_order();
        track.sort_by_key(|k| (order.get(&k.seg).copied().unwrap_or(usize::MAX), k.at));
        track.dedup_by(|a, b| a.seg == b.seg && a.at == b.at);
    }
    Ok(vec![Op::SetTrack {
        scene: scene.id().clone(),
        id: element.id().clone(),
        property: Property::Opacity,
        track,
    }])
}

/// The ops that give elements a birth in a segment and, optionally, a fade-in.
pub fn born_here(
    scene: &Scene,
    ids: &[ElementId],
    index: usize,
    fade_ms: Option<u32>,
    defaults: &Defaults,
) -> Result<Vec<Op>, OpError> {
    let segment = scene
        .segments()
        .get(index)
        .ok_or(OpError::IndexOutOfRange)?
        .id()
        .clone();
    let mut ops = Vec::new();
    for id in ids {
        let element = scene
            .element(id)
            .ok_or_else(|| OpError::UnknownElement(id.to_string()))?;
        ops.push(Op::SetLifetime {
            scene: scene.id().clone(),
            id: id.clone(),
            lifetime: Lifetime {
                from: Some(segment.clone()),
                to: element.lifetime().to.clone(),
            },
        });
        if let Some(fade_ms) = fade_ms {
            ops.push(Op::SetTrack {
                scene: scene.id().clone(),
                id: id.clone(),
                property: Property::Opacity,
                track: fade_in_track(&segment, fade_ms, defaults.transition_ease),
            });
        }
    }
    Ok(ops)
}
