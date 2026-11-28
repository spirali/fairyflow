//! What each window shows: the slide in the projector's and the single window, and the
//! presenter's layout of the current slide, the next stop and the position
//! (specs/014-export-player/design-addendum.md).

use crate::player::{Player, QUIT_HINT};
use fairyflow_core::Stop;

/// An area of a window, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// The only window.
    Single,
    /// The slide for the audience.
    Projector,
    Presenter,
}

/// An opaque color as red, green and blue, with its opacity.
pub type Rgba = [u8; 4];

pub const GROUND: Rgba = [0x16, 0x18, 0x26, 0xff];
pub const SURFACE: Rgba = [0x23, 0x25, 0x32, 0xff];
/// The text color at 16%.
pub const DIVIDER: Rgba = [0xe9, 0xe9, 0xed, 41];
pub const TEXT: Rgba = [0xe9, 0xe9, 0xed, 0xff];
pub const NEUTRAL_400: Rgba = [0xb2, 0xb6, 0xca, 0xff];
pub const NEUTRAL_500: Rgba = [0x93, 0x97, 0xab, 0xff];
pub const NEUTRAL_800: Rgba = [0x3f, 0x42, 0x4d, 0xff];
/// `oklch(0.82 0.11 80)`.
pub const WARNING: Rgba = [0xe9, 0xc4, 0x6a, 0xff];
pub const BLACK: Rgba = [0, 0, 0, 0xff];

pub const STATUS_HEIGHT: f64 = 40.0;
pub const PADDING: f64 = 16.8;
pub const STATUS_SIZE: f64 = 12.5;
pub const LABEL_SIZE: f64 = 11.0;
/// Below this logical width the next stop goes under the current slide.
const STACKED_BELOW: f64 = 900.0;
/// Below this logical width the next stop is not shown.
const NO_NEXT_BELOW: f64 = 500.0;

/// The areas of the presenter window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PresenterLayout {
    /// Where the current slide is fitted.
    pub current: Rect,
    /// Where the label and preview of the next stop go.
    pub next: Option<Rect>,
    /// The status bar.
    pub status: Rect,
}

/// The layout of a presenter window of `size` physical pixels at `scale`.
pub fn layout((width, height): (u32, u32), scale: f64) -> PresenterLayout {
    let status_height = ((STATUS_HEIGHT * scale).round() as u32).min(height);
    let above = height - status_height;
    let padding = (PADDING * scale).round() as u32;
    let inside = |x: u32, y: u32, w: u32, h: u32| Rect {
        x: x + padding,
        y: y + padding,
        w: w.saturating_sub(2 * padding),
        h: h.saturating_sub(2 * padding),
    };
    let logical = f64::from(width) / scale;
    let (current, next) = if logical < NO_NEXT_BELOW {
        (inside(0, 0, width, above), None)
    } else if logical < STACKED_BELOW {
        let top = (f64::from(above) * 0.65).round() as u32;
        (
            inside(0, 0, width, top),
            Some(inside(0, top, width, above - top)),
        )
    } else {
        let left = (f64::from(width) * 0.7).round() as u32;
        (
            inside(0, 0, left, above),
            Some(inside(left, 0, width - left, above)),
        )
    };
    PresenterLayout {
        current,
        next,
        status: Rect {
            x: 0,
            y: above,
            w: width,
            h: status_height,
        },
    }
}

/// The largest rectangle with the slide's proportions in the middle of `area`.
pub fn fitted(area: Rect, (w, h): (u32, u32)) -> Rect {
    let scale = (f64::from(area.w) / f64::from(w)).min(f64::from(area.h) / f64::from(h));
    let fit_w = ((f64::from(w) * scale).round() as u32).min(area.w);
    let fit_h = ((f64::from(h) * scale).round() as u32).min(area.h);
    Rect {
        x: area.x + (area.w - fit_w) / 2,
        y: area.y + (area.h - fit_h) / 2,
        w: fit_w,
        h: fit_h,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// One thing a window shows, in drawing order.
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    /// The talk at the current moment, fitted into the area.
    Current {
        area: Rect,
        background: Rgba,
    },
    /// The preview of the stop coming up.
    Next {
        area: Rect,
        at: Stop,
    },
    Fill {
        area: Rect,
        color: Rgba,
    },
    /// A line of text, placed in the area by `align` and centered in its height.
    Text {
        area: Rect,
        text: String,
        size: f64,
        color: Rgba,
        align: Align,
    },
    /// The quit hint over the single window's slide, near its bottom.
    Pill {
        text: String,
        scale: f64,
    },
}

/// The number, from 1, of the stop the status shows within the scene: the current one, or while
/// a segment plays, the one being played toward; and the scene's number of stops.
pub fn shown_stop(player: &Player) -> (usize, usize) {
    let (number, count) = player.position.stop_number(player.talk.scenes());
    let timeline = &player.position.timeline;
    if !timeline.is_playing() {
        return (number, count);
    }
    // A segment lies between stop `index + 1` and stop `index + 2`.
    let towards = if timeline.is_reversing() {
        timeline.index() + 1
    } else {
        timeline.index() + 2
    };
    (towards, count)
}

/// The stop after the one the status shows, or `None` at the end of the talk.
pub fn preview_stop(player: &Player) -> Option<Stop> {
    let stops = player.talk.stops();
    let first = stops
        .iter()
        .position(|s| s.scene == player.position.scene)?;
    let (number, _) = shown_stop(player);
    stops.get(first + number).copied()
}

fn presenter_items(player: &Player, size: (u32, u32), scale: f64) -> Vec<Item> {
    let areas = layout(size, scale);
    let px = |v: f64| (v * scale).round() as u32;
    let mut items = vec![
        Item::Fill {
            area: Rect {
                x: 0,
                y: 0,
                w: size.0,
                h: size.1,
            },
            color: GROUND,
        },
        Item::Current {
            area: areas.current,
            background: GROUND,
        },
    ];
    if let Some(next) = areas.next {
        match preview_stop(player) {
            Some(at) => {
                let label_height = px(LABEL_SIZE * 1.8).min(next.h);
                let label = if at.scene == player.position.scene {
                    "NEXT".to_string()
                } else {
                    format!("NEXT \u{b7} {}", player.talk.scenes()[at.scene].name())
                };
                items.push(Item::Text {
                    area: Rect {
                        h: label_height,
                        ..next
                    },
                    text: label,
                    size: LABEL_SIZE * scale,
                    color: NEUTRAL_500,
                    align: Align::Left,
                });
                // As wide as the area, from its top, with room for the border.
                let border = px(1.0).max(1);
                let below = Rect {
                    x: next.x + border,
                    y: next.y + label_height + border,
                    w: next.w.saturating_sub(2 * border),
                    h: next.h.saturating_sub(label_height + 2 * border),
                };
                let mut preview = fitted(below, player.talk.settings().resolution);
                preview.y = below.y;
                if preview.w > 0 && preview.h > 0 {
                    items.push(Item::Fill {
                        area: Rect {
                            x: preview.x - border,
                            y: preview.y - border,
                            w: preview.w + 2 * border,
                            h: preview.h + 2 * border,
                        },
                        color: NEUTRAL_800,
                    });
                    items.push(Item::Next { area: preview, at });
                }
            }
            None => items.push(Item::Text {
                area: next,
                text: "End of talk".to_string(),
                size: STATUS_SIZE * scale,
                color: NEUTRAL_400,
                align: Align::Center,
            }),
        }
    }
    let status = areas.status;
    items.push(Item::Fill {
        area: status,
        color: SURFACE,
    });
    items.push(Item::Fill {
        area: Rect {
            h: px(1.0).max(1).min(status.h),
            ..status
        },
        color: DIVIDER,
    });
    let padded = Rect {
        x: status.x + px(PADDING),
        w: status.w.saturating_sub(2 * px(PADDING)),
        ..status
    };
    let mut text = |text: String, color, align| {
        items.push(Item::Text {
            area: padded,
            text,
            size: STATUS_SIZE * scale,
            color,
            align,
        });
    };
    let scene = &player.talk.scenes()[player.position.scene];
    let mut place = format!(
        "Scene {} of {}",
        player.position.scene + 1,
        player.talk.scenes().len()
    );
    if !scene.name().is_empty() {
        place = format!("{place} \u{b7} {}", scene.name());
    }
    text(place, TEXT, Align::Left);
    let (number, count) = shown_stop(player);
    text(format!("stop {number} of {count}"), TEXT, Align::Center);
    if player.quit_armed_until.is_some() {
        text(QUIT_HINT.to_string(), WARNING, Align::Right);
    }
    items
}

/// What the window with `role`, `size` physical pixels at `scale`, shows now.
pub fn draw_list(role: Role, player: &Player, size: (u32, u32), scale: f64) -> Vec<Item> {
    if role == Role::Presenter {
        return presenter_items(player, size, scale);
    }
    let mut items = vec![Item::Current {
        area: Rect {
            x: 0,
            y: 0,
            w: size.0,
            h: size.1,
        },
        background: BLACK,
    }];
    // The audience's window never shows the hint.
    if role == Role::Single && player.quit_armed_until.is_some() {
        items.push(Item::Pill {
            text: QUIT_HINT.to_string(),
            scale,
        });
    }
    items
}
