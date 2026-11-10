//! Small pictures of a slide, encoded for sending to the browser.

use crate::{RenderContext, render};
use ff2_core::{ResolvedScene, Settings};
use image::{ExtendedColorType, ImageEncoder, codecs::png::PngEncoder};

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
    let mut png = Vec::new();
    PngEncoder::new(&mut png)
        .write_image(
            pixmap.data(),
            pixmap.width(),
            pixmap.height(),
            ExtendedColorType::Rgba8,
        )
        .expect("a rendered slide always encodes");
    base64(&png)
}

#[cfg(test)]
mod tests {
    use super::base64;

    #[test]
    fn encodes_every_padding_length() {
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
    }
}
