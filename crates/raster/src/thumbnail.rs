//! Small pictures of a slide, encoded for sending to the browser.

use crate::render::{ImageSpec, render_image};
use crate::{Inheritable, NodeBox, Position, RenderContext, Size, image_cache, render};
use fairyflow_core::{ResolvedScene, Settings};
use image::{ExtendedColorType, ImageEncoder, codecs::png::PngEncoder};
use tiny_skia::{Pixmap, Transform};

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let group = u32::from(chunk[0]) << 16
            | u32::from(*chunk.get(1).unwrap_or(&0)) << 8
            | u32::from(*chunk.get(2).unwrap_or(&0));
        out.push(ALPHABET[(group >> 18) as usize & 63] as char);
        out.push(ALPHABET[(group >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            ALPHABET[(group >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            ALPHABET[group as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

/// Renders a slide `width` pixels wide as base64-encoded PNG.
pub fn thumbnail_png(
    context: &RenderContext,
    resolved: &ResolvedScene,
    settings: &Settings,
    width: u32,
) -> String {
    let pixmap = render(context, resolved, settings, width, None);
    encode(pixmap.data(), pixmap.width(), pixmap.height())
}

/// RGBA pixels as base64-encoded PNG.
fn encode(pixels: &[u8], width: u32, height: u32) -> String {
    let mut png = Vec::new();
    PngEncoder::new(&mut png)
        .write_image(pixels, width, height, ExtendedColorType::Rgba8)
        .expect("rendered pixels always encode");
    base64(&png)
}

/// An image file as the canvas draws it, as large as fits and centered in a transparent
/// `size`×`size` square, as base64-encoded PNG (feature 026). `None` if the file is missing or
/// cannot be decoded.
pub fn image_thumbnail_png(context: &RenderContext, path: &str, size: u32) -> Option<String> {
    image_cache::load_image_checked(context, path).ok()?;
    let pixmap = image_square(context, path, size)?;
    // PNG holds straight alpha; the renderer's pixels are premultiplied.
    let pixels: Vec<u8> = pixmap
        .pixels()
        .iter()
        .flat_map(|pixel| {
            let c = pixel.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect();
    Some(encode(&pixels, size, size))
}

fn image_square(context: &RenderContext, path: &str, size: u32) -> Option<Pixmap> {
    let mut pixmap = Pixmap::new(size, size)?;
    let side = f64::from(size);
    let square = Size {
        width: side,
        height: side,
    };
    let node_box = NodeBox {
        position: Position::new(0.0, 0.0),
        size: square,
        z_level: Inheritable::Own(0.0),
        scale_x: 1.0,
        scale_y: 1.0,
        rotation: 0.0,
        pivot_x: 0.0,
        pivot_y: 0.0,
    };
    let spec = ImageSpec {
        path,
        size: square,
        keep_aspect: true,
        layers: &[],
        hidden_layers: &[],
    };
    render_image(
        context,
        &spec,
        &mut pixmap.as_mut(),
        Transform::identity(),
        &node_box,
        1.0,
        None,
    );
    Some(pixmap)
}

#[cfg(test)]
mod tests {
    use super::{base64, image_square, image_thumbnail_png};
    use crate::RenderContext;

    #[test]
    fn encodes_every_padding_length() {
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
    }

    #[test]
    fn a_wide_image_is_fitted_and_centered_in_the_square() {
        let dir = tempfile::tempdir().unwrap();
        image::RgbaImage::from_pixel(200, 50, image::Rgba([255, 0, 0, 255]))
            .save(dir.path().join("wide.png"))
            .unwrap();
        let context = RenderContext::for_project(dir.path(), &Default::default(), false).0;
        let square = image_square(&context, "wide.png", 24).unwrap();
        let alpha = |y: u32| square.pixel(12, y).unwrap().alpha();
        assert_eq!((alpha(0), alpha(12), alpha(23)), (0, 255, 0));
        assert!(image_thumbnail_png(&context, "wide.png", 24).is_some());
        assert_eq!(image_thumbnail_png(&context, "gone.png", 24), None);
    }
}
