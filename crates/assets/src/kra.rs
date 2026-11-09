//! Reader for the merged image stored in a Krita `.kra` file.

use image::{ImageDecoder, ImageFormat, ImageReader, Limits, RgbaImage};
use std::io::{Cursor, Read};
use thiserror::Error;

const MERGED_IMAGE: &str = "mergedimage.png";
const MAX_COMPRESSED_ENTRY: u64 = 512 * 1024 * 1024;
const MAX_DIMENSION: u32 = 32_768;
const MAX_DECODED_BYTES: u64 = 2 * 1024 * 1024 * 1024;

#[derive(Debug, Error)]
pub enum KraError {
    #[error("not a Krita file: {0}")]
    NotZip(String),
    #[error("file has no merged image (Krita autosaves do not store one)")]
    MissingMergedImage,
    #[error("merged image cannot be decoded: {0}")]
    UndecodableImage(String),
    #[error("merged image is larger than the supported limit")]
    TooLarge,
}

/// Reads and decodes the merged image from the bytes of a `.kra` file.
pub fn read_merged_image(bytes: &[u8]) -> Result<RgbaImage, KraError> {
    let mut archive =
        zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| KraError::NotZip(e.to_string()))?;
    let entry = archive
        .by_name(MERGED_IMAGE)
        .map_err(|_| KraError::MissingMergedImage)?;
    if entry.size() > MAX_COMPRESSED_ENTRY {
        return Err(KraError::TooLarge);
    }
    let mut png = Vec::with_capacity(entry.size() as usize);
    entry
        .take(MAX_COMPRESSED_ENTRY + 1)
        .read_to_end(&mut png)
        .map_err(|e| KraError::UndecodableImage(e.to_string()))?;
    if png.len() as u64 > MAX_COMPRESSED_ENTRY {
        return Err(KraError::TooLarge);
    }
    decode_png(&png)
}

fn decode_png(png: &[u8]) -> Result<RgbaImage, KraError> {
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_DIMENSION);
    limits.max_image_height = Some(MAX_DIMENSION);
    limits.max_alloc = Some(MAX_DECODED_BYTES);

    let mut reader = ImageReader::with_format(Cursor::new(png), ImageFormat::Png);
    reader.limits(limits);
    let decoder = reader.into_decoder().map_err(map_image_error)?;
    let (width, height) = decoder.dimensions();
    if u64::from(width) * u64::from(height) * 4 > MAX_DECODED_BYTES {
        return Err(KraError::TooLarge);
    }
    let image = image::DynamicImage::from_decoder(decoder).map_err(map_image_error)?;
    Ok(image.into_rgba8())
}

fn map_image_error(error: image::ImageError) -> KraError {
    match error {
        image::ImageError::Limits(_) => KraError::TooLarge,
        other => KraError::UndecodableImage(other.to_string()),
    }
}
