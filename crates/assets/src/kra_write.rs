//! Writes a new, empty Krita drawing with one layer to paint on. The layout is
//! in specs/006-krita-loop/contracts/kra-file.md.

use image::ImageEncoder;
use std::io::{Cursor, Write};
use thiserror::Error;
use zip::write::SimpleFileOptions;

/// The layer the author paints on.
pub const DRAWING_LAYER: &str = "drawing";

/// The sRGB profile Krita stores with every layer and image it saves. Without
/// it, Krita opens a file but says "There were problems opening" it.
pub const SRGB_PROFILE: &[u8] = include_bytes!("../data/sRGB-elle-V2-srgbtrc.icc");

const TILE: u32 = 64;
const PREVIEW_SIZE: u32 = 256;

#[derive(Debug, Error)]
pub enum KraWriteError {
    #[error("the drawing must be at least one pixel each way")]
    Empty,
    #[error("could not write the drawing: {0}")]
    Write(String),
}

fn failed(error: impl ToString) -> KraWriteError {
    KraWriteError::Write(error.to_string())
}

/// A version 4 UUID from the system's random source. Without one, as in a
/// browser, a counter keeps layers distinct, which is all Krita needs.
fn uuid() -> String {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let mut bytes = [0u8; 16];
    let random = std::fs::File::open("/dev/urandom")
        .and_then(|mut f| std::io::Read::read_exact(&mut f, &mut bytes));
    if random.is_err() {
        let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        bytes[..8].copy_from_slice(&n.to_le_bytes());
    }
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

fn maindoc(width: u32, height: u32) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE DOC PUBLIC '-//KDE//DTD krita 2.0//EN' 'http://www.calligra.org/DTD/krita-2.0.dtd'>
<DOC xmlns="http://www.calligra.org/DTD/krita" editor="Krita" kritaVersion="5.2.0" syntaxVersion="2.0">
 <IMAGE mime="application/x-kra" y-res="72" x-res="72" description="" name="drawing" profile="sRGB-elle-V2-srgbtrc.icc" width="{width}" colorspacename="RGBA" height="{height}">
  <layers>
   <layer colorlabel="0" compositeop="normal" intimeline="0" opacity="255" filename="layer1" x="0" visible="1" nodetype="paintlayer" name="{DRAWING_LAYER}" y="0" collapsed="0" locked="0" uuid="{{{}}}" colorspacename="RGBA" channelflags="" channellockflags="" onionskin="0"/>
  </layers>
 </IMAGE>
</DOC>
"#,
        uuid()
    )
}

/// Krita's tiled pixel data for an empty layer: a header with no tiles.
fn empty_layer() -> Vec<u8> {
    format!("VERSION 2\nTILEWIDTH {TILE}\nTILEHEIGHT {TILE}\nPIXELSIZE 4\nDATA 0\n").into_bytes()
}

fn transparent_png(width: u32, height: u32) -> Result<Vec<u8>, KraWriteError> {
    let mut bytes = Vec::new();
    let pixels = vec![0u8; width as usize * height as usize * 4];
    image::codecs::png::PngEncoder::new(Cursor::new(&mut bytes))
        .write_image(&pixels, width, height, image::ExtendedColorType::Rgba8)
        .map_err(failed)?;
    Ok(bytes)
}

/// The bytes of a new, empty drawing of `width` × `height` pixels.
pub fn write_drawing(width: u32, height: u32) -> Result<Vec<u8>, KraWriteError> {
    if width == 0 || height == 0 {
        return Err(KraWriteError::Empty);
    }
    let scale = (PREVIEW_SIZE as f64 / f64::from(width.max(height))).min(1.0);
    let preview = (
        ((f64::from(width) * scale).round() as u32).max(1),
        ((f64::from(height) * scale).round() as u32).max(1),
    );

    let mut bytes = Vec::new();
    let mut zip = zip::ZipWriter::new(Cursor::new(&mut bytes));
    let stored = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let deflated =
        SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut entry = |name: &str, options: SimpleFileOptions, data: &[u8]| {
        zip.start_file(name, options).map_err(failed)?;
        zip.write_all(data).map_err(failed)
    };
    // Krita and other readers expect the mime type first and uncompressed.
    entry("mimetype", stored, b"application/x-krita")?;
    entry("maindoc.xml", deflated, maindoc(width, height).as_bytes())?;
    entry(
        "documentinfo.xml",
        deflated,
        b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<document-info xmlns=\"http://www.calligra.org/DTD/document-info\"/>\n",
    )?;
    entry("drawing/layers/layer1", deflated, &empty_layer())?;
    entry("drawing/layers/layer1.defaultpixel", deflated, &[0; 4])?;
    entry("drawing/layers/layer1.icc", deflated, SRGB_PROFILE)?;
    entry("drawing/annotations/icc", deflated, SRGB_PROFILE)?;
    entry(
        "mergedimage.png",
        deflated,
        &transparent_png(width, height)?,
    )?;
    entry(
        "preview.png",
        deflated,
        &transparent_png(preview.0, preview.1)?,
    )?;
    zip.finish().map_err(failed)?;
    Ok(bytes)
}
