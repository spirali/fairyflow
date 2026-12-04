//! The Lifetime section of the panel: when an element exists, and how it fades and wipes.

use super::PanelInput;
use crate::protocol::{Fade, LifetimeView, SegmentRef, Wipe, WipeKind};
use fairyflow_core::{Element, Scene};

/// Fades read back from opacity keys (research R-07), with the console's rules.
pub fn fades(scene: &Scene, element: &Element) -> (Fade, Fade) {
    use fairyflow_core::timeline::{FadeSide, FadeState, fade_state};
    let convert = |state| match state {
        FadeState::None => Fade::None,
        FadeState::Ms(ms) => Fade::Seconds {
            value: f64::from(ms) / 1000.0,
        },
        FadeState::Custom => Fade::Custom,
    };
    (
        convert(fade_state(scene, element, FadeSide::In)),
        convert(fade_state(scene, element, FadeSide::Out)),
    )
}

/// Wipes read back from clip keys, with the console's rules.
pub fn wipes(scene: &Scene, element: &Element) -> (Wipe, Wipe) {
    use fairyflow_core::timeline::{FadeSide, WipeState, wipe_state};
    let convert = |state| match state {
        WipeState::None => Wipe {
            kind: WipeKind::None,
            direction: None,
            seconds: None,
        },
        WipeState::Wipe(direction, ms) => Wipe {
            kind: WipeKind::Wipe,
            direction: Some(direction.name().to_string()),
            seconds: Some(f64::from(ms) / 1000.0),
        },
        WipeState::Custom => Wipe {
            kind: WipeKind::Custom,
            direction: None,
            seconds: None,
        },
    };
    (
        convert(wipe_state(scene, element, FadeSide::In)),
        convert(wipe_state(scene, element, FadeSide::Out)),
    )
}

pub(super) fn lifetime_view(ctx: &PanelInput<'_>, element: &Element) -> LifetimeView {
    let scene = ctx.scene;
    let cue = |index: usize| {
        scene
            .segments()
            .get(index)
            .and_then(|s| s.cue().map(str::to_string))
    };
    let index_of = |id: &Option<fairyflow_core::SegmentId>| {
        id.as_ref()
            .and_then(|id| scene.segment_index(id))
            .map(|i| SegmentRef {
                index: i as u32,
                cue: cue(i),
            })
    };
    let lifetime = element.lifetime();
    let (fade_in, fade_out) = fades(scene, element);
    let (wipe_in, wipe_out) = wipes(scene, element);
    LifetimeView {
        born: index_of(&lifetime.from),
        dies: index_of(&lifetime.to),
        fade_in,
        fade_out,
        wipe_in,
        wipe_out,
        segments: (0..scene.segments().len())
            .map(|i| SegmentRef {
                index: i as u32,
                cue: cue(i),
            })
            .collect(),
        playhead_segment: ctx.playhead.0 as u32,
    }
}
