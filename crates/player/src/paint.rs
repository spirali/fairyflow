//! Draws a window's items to pixels. The talk is drawn by its own render context and the
//! player's own text by another, which holds only the embedded Inter (R-17).

use crate::presenter::{Align, Item, PADDING, Rect, Rgba, STATUS_SIZE, SURFACE, TEXT};
use crate::talk::LoadedTalk;
use fairyflow_core::Stop;
use fairyflow_raster::build::{self, RectStyle, TextOptions};
use fairyflow_raster::{Color, Node, NodeKind, RenderContext, render_scene};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use tiny_skia::{FilterQuality, Pixmap, PixmapPaint, Transform};

const INTER: &[u8] = include_bytes!("../assets/Inter-Regular.ttf");
const FAMILY: &str = "Inter";
/// How many drawn stills are kept: the current slide and the preview, in two windows.
const STILLS: usize = 6;
/// How many drawn lines of text are kept before starting over.
const LINES: usize = 64;

/// A line of text as drawn: its words, size and color.
type LineKey = (String, u64, Rgba);

#[derive(Debug, Clone, Copy, PartialEq)]
struct Still {
    scene: usize,
    segment: usize,
    ms: f64,
    size: (u32, u32),
}

pub struct Painter {
    ui: RenderContext,
    /// Recently drawn stills, the newest last.
    stills: Vec<(Still, Arc<Pixmap>)>,
    /// Lines of text already drawn: the presenter's change only with the position.
    lines: HashMap<LineKey, Arc<Pixmap>>,
    /// While a window is being resized, the preview is stretched from the last one drawn.
    pub resizing: bool,
}

/// Puts an opaque `image` on the canvas at `(x, y)`, row by row: much faster than blending,
/// which an animation's every frame would otherwise pay for.
fn copy(canvas: &mut Pixmap, image: &Pixmap, x: u32, y: u32) {
    let width = image.width().min(canvas.width().saturating_sub(x)) as usize * 4;
    let rows = image.height().min(canvas.height().saturating_sub(y)) as usize;
    let (from, to) = (image.width() as usize * 4, canvas.width() as usize * 4);
    let start = y as usize * to + x as usize * 4;
    for row in 0..rows {
        canvas.data_mut()[start + row * to..][..width]
            .copy_from_slice(&image.data()[row * from..][..width]);
    }
}

fn color([r, g, b, a]: Rgba) -> Color {
    Color::from_rgba8(r, g, b, a)
}

fn blit(canvas: &mut Pixmap, image: &Pixmap, x: i32, y: i32) {
    canvas.draw_pixmap(
        x,
        y,
        image.as_ref(),
        &PixmapPaint::default(),
        Transform::identity(),
        None,
    );
}

/// The width and height of a text node.
fn size_of(node: &Node) -> (f64, f64) {
    match &node.kind {
        NodeKind::Text { node_box, .. } => (node_box.size.width, node_box.size.height),
        _ => (0.0, 0.0),
    }
}

impl Default for Painter {
    fn default() -> Painter {
        Painter::new()
    }
}

impl Painter {
    pub fn new() -> Painter {
        let ui = RenderContext::from_embedded(
            &[(INTER.to_vec(), 0)],
            &BTreeMap::from([("sans-serif".to_string(), FAMILY.to_string())]),
            &[],
        );
        Painter {
            ui,
            stills: Vec::new(),
            lines: HashMap::new(),
            resizing: false,
        }
    }

    /// A still of the talk, drawn once for each moment and size.
    fn still(&mut self, talk: &LoadedTalk, at: Stop, size: (u32, u32)) -> Arc<Pixmap> {
        let key = Still {
            scene: at.scene,
            segment: at.segment,
            ms: at.ms,
            size,
        };
        let found = self.stills.iter().position(|(k, _)| *k == key);
        let entry = match found {
            Some(index) => self.stills.remove(index),
            None => (key, Arc::new(talk.still(at, size.0, size.1))),
        };
        let still = entry.1.clone();
        self.stills.push(entry);
        if self.stills.len() > STILLS {
            self.stills.remove(0);
        }
        still
    }

    /// Draws the preview of `at` into `area`. It is drawn once for each stop, and again at the
    /// new size once resizing ends.
    fn preview(&mut self, canvas: &mut Pixmap, talk: &LoadedTalk, area: Rect, at: Stop) {
        let old = self
            .stills
            .iter()
            .rev()
            .find(|(k, _)| k.scene == at.scene && k.segment == at.segment && k.ms == at.ms);
        if self.resizing
            && let Some((key, image)) = old
        {
            let transform = Transform::from_row(
                area.w as f32 / key.size.0 as f32,
                0.0,
                0.0,
                area.h as f32 / key.size.1 as f32,
                area.x as f32,
                area.y as f32,
            );
            let paint = PixmapPaint {
                quality: FilterQuality::Bilinear,
                ..PixmapPaint::default()
            };
            canvas.draw_pixmap(0, 0, (**image).as_ref(), &paint, transform, None);
            return;
        }
        let image = self.still(talk, at, (area.w, area.h));
        blit(canvas, &image, area.x as i32, area.y as i32);
    }

    /// A line of text, `size` pixels high, as an image of its own with a clear background.
    fn line(&mut self, text: &str, size: f64, ink: Rgba) -> Arc<Pixmap> {
        let key = (text.to_string(), size.to_bits(), ink);
        if let Some(found) = self.lines.get(&key) {
            return found.clone();
        }
        if self.lines.len() >= LINES {
            self.lines.clear();
        }
        let drawn = Arc::new(self.draw_line(text, size, ink));
        self.lines.insert(key, drawn.clone());
        drawn
    }

    fn draw_line(&self, text: &str, size: f64, ink: Rgba) -> Pixmap {
        let node = build::text(
            &self.ui,
            1,
            0.0,
            0.0,
            text,
            TextOptions {
                family: FAMILY,
                size,
                color: color(ink),
            },
        );
        let (w, h) = size_of(&node);
        let scene = build::scene(
            w.ceil().max(1.0),
            h.ceil().max(1.0),
            Color::from_rgba8(0, 0, 0, 0),
            vec![node],
        );
        render_scene(&self.ui, &scene, 1.0)
    }

    fn fill(canvas: &mut Pixmap, area: Rect, ink: Rgba) {
        let [r, g, b, a] = ink;
        let mut paint = tiny_skia::Paint::default();
        paint.set_color_rgba8(r, g, b, a);
        if let Some(rect) =
            tiny_skia::Rect::from_xywh(area.x as f32, area.y as f32, area.w as f32, area.h as f32)
        {
            canvas.fill_rect(rect, &paint, Transform::identity(), None);
        }
    }

    /// The quit hint: a rounded pill near the bottom center.
    fn pill(&mut self, canvas: &mut Pixmap, text: &str, scale: f64) {
        let line = self.line(text, STATUS_SIZE * scale, TEXT);
        let (pad_x, pad_y) = (PADDING * scale, PADDING / 2.0 * scale);
        let w = f64::from(line.width()) + 2.0 * pad_x;
        let h = f64::from(line.height()) + 2.0 * pad_y;
        let [r, g, b, _] = SURFACE;
        let background = build::rect(
            1,
            0.0,
            0.0,
            w.ceil(),
            h.ceil(),
            RectStyle {
                // 90% opaque.
                fill: Color::from_rgba8(r, g, b, 230),
                stroke: None,
                corner_radius: 8.0 * scale,
            },
        );
        let scene = build::scene(
            w.ceil(),
            h.ceil(),
            Color::from_rgba8(0, 0, 0, 0),
            vec![background],
        );
        let pill = render_scene(&self.ui, &scene, 1.0);
        let x = (i64::from(canvas.width()) - i64::from(pill.width())) / 2;
        let y = i64::from(canvas.height())
            - i64::from(pill.height())
            - (2.0 * PADDING * scale).round() as i64;
        blit(canvas, &pill, x as i32, y.max(0) as i32);
        blit(
            canvas,
            &line,
            (x as f64 + pad_x).round() as i32,
            (y.max(0) as f64 + pad_y).round() as i32,
        );
    }

    /// Draws `items` into a window of `size` pixels. `at` is the current moment; while
    /// `animating` it is drawn on every core and not kept.
    pub fn paint(
        &mut self,
        talk: &LoadedTalk,
        items: &[Item],
        size: (u32, u32),
        at: Stop,
        animating: bool,
    ) -> Pixmap {
        let (width, height) = (size.0.max(1), size.1.max(1));
        let mut canvas = Pixmap::new(width, height).expect("a window size");
        let whole_window = Rect {
            x: 0,
            y: 0,
            w: width,
            h: height,
        };
        // A window with a ground of its own starts with it; the others start black.
        let (ground, items) = match items.split_first() {
            Some((Item::Fill { area, color }, rest)) if *area == whole_window => (*color, rest),
            Some((Item::Current { area, .. }, _)) if *area == whole_window => ([0; 4], items),
            _ => ([0, 0, 0, 255], items),
        };
        if ground[3] > 0 {
            let [r, g, b, a] = ground;
            canvas.fill(tiny_skia::Color::from_rgba8(r, g, b, a));
        }
        for item in items {
            match item {
                Item::Current { area, background } => {
                    if area.w == 0 || area.h == 0 {
                        continue;
                    }
                    if *area == whole_window {
                        // The slide on black fills the window.
                        canvas = if animating {
                            talk.frame(at, width, height, &color(*background))
                        } else {
                            (*self.still(talk, at, (width, height))).clone()
                        };
                        continue;
                    }
                    // Only the slide itself, so the presenter's ground shows around it.
                    let slide = crate::presenter::fitted(*area, talk.settings().resolution);
                    if slide.w == 0 || slide.h == 0 {
                        continue;
                    }
                    let image = if animating {
                        Arc::new(talk.frame(at, slide.w, slide.h, &color(*background)))
                    } else {
                        self.still(talk, at, (slide.w, slide.h))
                    };
                    copy(&mut canvas, &image, slide.x, slide.y);
                }
                Item::Next { area, at } => self.preview(&mut canvas, talk, *area, *at),
                Item::Fill { area, color } => Painter::fill(&mut canvas, *area, *color),
                Item::Text {
                    area,
                    text,
                    size,
                    color,
                    align,
                } => {
                    let line = self.line(text, *size, *color);
                    let spare = i64::from(area.w) - i64::from(line.width());
                    let x = i64::from(area.x)
                        + match align {
                            Align::Left => 0,
                            Align::Center => spare / 2,
                            Align::Right => spare,
                        };
                    let y = i64::from(area.y) + (i64::from(area.h) - i64::from(line.height())) / 2;
                    blit(&mut canvas, &line, x as i32, y as i32);
                }
                Item::Pill { text, scale } => self.pill(&mut canvas, text, *scale),
            }
        }
        canvas
    }
}
