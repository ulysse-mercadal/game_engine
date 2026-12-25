use crate::ImportError;
use image::{ImageReader, Limits};
use scene_types::Image;
use std::io::Cursor;

/// The largest side that most graphics cards accept.
const MAX_SIDE: u32 = 16384;

/// Width and height of an image file, without reading its pixels.
///
/// # Arguments
///
/// * `content` - The whole file.
///
/// # Errors
///
/// Fails if the format is unknown, or if the start of the file is damaged.
pub fn image_size(content: &[u8]) -> Result<[u32; 2], ImportError> {
    let failed = |error: &dyn std::fmt::Display| ImportError::new(error.to_string());
    let reader = ImageReader::new(Cursor::new(content)).with_guessed_format();
    let reader = reader.map_err(|error| failed(&error))?;
    let size = reader.into_dimensions().map_err(|error| failed(&error))?;
    Ok(size.into())
}

/// Reads the content of an image file.
///
/// # Arguments
///
/// * `content` - What is in the file.
///
/// # Errors
///
/// Fails if the format is not known, if the content is damaged, or if the image is too
/// large.
pub fn decode_image(content: &[u8]) -> Result<Image, ImportError> {
    let failed = |error: &dyn std::fmt::Display| ImportError::new(error.to_string());
    let reader = ImageReader::new(Cursor::new(content)).with_guessed_format();
    let mut reader = reader.map_err(|error| failed(&error))?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    reader.limits(limits);
    let decoded = reader.decode().map_err(|error| failed(&error))?;
    let pixels = decoded.into_rgba8();
    Image::new(pixels.dimensions().into(), pixels.into_raw()).map_err(|error| failed(&error))
}
