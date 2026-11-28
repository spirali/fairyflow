//! Images: SVG as vector graphics, the others as bitmaps.

use crate::{opacity, transform, visible};
use fairyflow_raster::image_cache::{self, CachedImageKind, RawPixmap};
use fairyflow_raster::{
    AffineTransform, ImagePlacement, NodeKind, RenderContext, transform_node_box,
};
use krilla::geom::{Size, Transform};
use krilla::image::{BitsPerComponent, CustomImage, Image, ImageColorspace};
use krilla::surface::Surface;
use krilla_svg::{SurfaceExt, SvgSettings};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

/// The pixels of a bitmap, colors not multiplied by their alpha.
#[derive(Clone)]
struct Pixels {
    color: Arc<Vec<u8>>,
    alpha: Arc<Vec<u8>>,
    size: (u32, u32),
}

impl Hash for Pixels {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.color.hash(state);
        self.alpha.hash(state);
        self.size.hash(state);
    }
}

impl CustomImage for Pixels {
    fn color_channel(&self) -> &[u8] {
        &self.color
    }

    fn alpha_channel(&self) -> Option<&[u8]> {
        Some(&self.alpha)
    }

    fn bits_per_component(&self) -> BitsPerComponent {
        BitsPerComponent::Eight
    }

    fn size(&self) -> (u32, u32) {
        self.size
    }

    fn icc_profile(&self) -> Option<&[u8]> {
        None
    }

    fn color_space(&self) -> ImageColorspace {
        ImageColorspace::Rgb
    }
}

/// The bitmaps made for the document, by image path and layer.
#[derive(Default)]
pub(crate) struct Images(HashMap<(String, usize), Option<Image>>);

impl Images {
    fn get(&mut self, path: &str, layer: usize, pixels: &RawPixmap) -> Option<Image> {
        self.0
            .entry((path.to_string(), layer))
            .or_insert_with(|| {
                let count = pixels.width as usize * pixels.height as usize;
                let mut color = Vec::with_capacity(count * 3);
                let mut alpha = Vec::with_capacity(count);
                for &[r, g, b, a] in pixels.data.as_chunks::<4>().0 {
                    let plain = |c: u8| match a {
                        0 => 0,
                        a => {
                            ((u32::from(c) * 255 + u32::from(a) / 2) / u32::from(a)).min(255) as u8
                        }
                    };
                    color.extend([plain(r), plain(g), plain(b)]);
                    alpha.push(a);
                }
                let pixels = Pixels {
                    color: Arc::new(color),
                    alpha: Arc::new(alpha),
                    size: (pixels.width, pixels.height),
                };
                // Interpolated, as the raster renderer scales it.
                Image::from_custom(pixels, true).ok()
            })
            .clone()
    }
}

/// Draws a bitmap whose top left corner is at `(x, y)`, scaled by `(sx, sy)`.
fn bitmap(surface: &mut Surface<'_>, image: Image, (x, y): (f32, f32), (sx, sy): (f32, f32)) {
    let (w, h) = image.size();
    let Some(size) = Size::from_wh(w as f32 * sx, h as f32 * sy) else {
        return;
    };
    surface.push_transform(&Transform::from_translate(x, y));
    surface.draw_image(image, size);
    surface.pop();
}

pub(crate) fn draw(
    surface: &mut Surface<'_>,
    node: &NodeKind,
    context: &RenderContext,
    images: &mut Images,
    parent: AffineTransform,
    parent_alpha: f32,
) {
    let NodeKind::Image {
        node_box,
        alpha,
        path,
        keep_aspect,
        ..
    } = node
    else {
        return;
    };
    let Some(cached) = image_cache::load_image(context, path) else {
        return;
    };
    let dest = (node_box.size.width as f32, node_box.size.height as f32);
    if dest.0 <= 0.0 || dest.1 <= 0.0 || cached.width <= 0.0 || cached.height <= 0.0 {
        return;
    }
    let place = ImagePlacement::new(dest, (cached.width, cached.height), *keep_aspect);
    let to_page = transform_node_box(node_box, parent);
    let alpha = parent_alpha * *alpha as f32;
    if !visible(to_page) || alpha <= 0.0 {
        return;
    }
    surface.push_transform(&transform(to_page));
    surface.push_opacity(opacity(alpha));
    match &cached.kind {
        CachedImageKind::Svg { tree, .. } => {
            let size = Size::from_wh(cached.width * place.sx, cached.height * place.sy);
            if let Some(size) = size {
                surface.push_transform(&Transform::from_translate(place.offset_x, place.offset_y));
                surface.draw_svg(tree, size, SvgSettings::default());
                surface.pop();
            }
        }
        CachedImageKind::Raster { pixmap } => {
            if let Some(image) = images.get(path, 0, pixmap) {
                bitmap(
                    surface,
                    image,
                    (place.offset_x, place.offset_y),
                    (place.sx, place.sy),
                );
            }
        }
        CachedImageKind::Ora { layers } => {
            // Bottom layer first.
            for (index, layer) in layers.iter().enumerate() {
                if let Some(image) = images.get(path, index, &layer.pixmap) {
                    let at = (
                        place.offset_x + layer.x as f32 * place.sx,
                        place.offset_y + layer.y as f32 * place.sy,
                    );
                    bitmap(surface, image, at, (place.sx, place.sy));
                }
            }
        }
    }
    surface.pop();
    surface.pop();
}
