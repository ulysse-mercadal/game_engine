use crate::ImportError;
use image::{DynamicImage, ImageReader, Limits};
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
    let pixels = decode(content)?.into_rgba8();
    let image = Image::new(pixels.dimensions().into(), pixels.into_raw());
    image.map_err(|error| ImportError::new(error.to_string()))
}

/// How light each pixel of an image is, with more steps than what is shown on a screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LightMap {
    size: [u32; 2],
    pixels: Vec<u16>,
}

impl LightMap {
    /// Reads the content of an image file. The transparency is not looked at.
    ///
    /// # Arguments
    ///
    /// * `content` - What is in the file.
    ///
    /// # Errors
    ///
    /// Fails if the format is not known, if the content is damaged, or if the image is too
    /// large.
    pub fn decode(content: &[u8]) -> Result<Self, ImportError> {
        let pixels = decode(content)?.into_luma16();
        Ok(Self {
            size: pixels.dimensions().into(),
            pixels: pixels.into_raw(),
        })
    }

    /// Width and height.
    pub fn size(&self) -> [u32; 2] {
        self.size
    }

    /// How light a pixel is, from 0 to 1.
    ///
    /// # Arguments
    ///
    /// * `across` - Its place from the left.
    /// * `down` - Its place from the top.
    ///
    /// # Panics
    ///
    /// Panics if it is not in the image.
    pub fn light(&self, across: u32, down: u32) -> f32 {
        let [width, _] = self.size.map(|side| side as usize);
        f32::from(self.pixels[down as usize * width + across as usize]) / f32::from(u16::MAX)
    }
}

/// The pixels of an image file, as they are in it.
///
/// # Arguments
///
/// * `content` - What is in the file.
fn decode(content: &[u8]) -> Result<DynamicImage, ImportError> {
    let failed = |error: &dyn std::fmt::Display| ImportError::new(error.to_string());
    let reader = ImageReader::new(Cursor::new(content)).with_guessed_format();
    let mut reader = reader.map_err(|error| failed(&error))?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    reader.limits(limits);
    reader.decode().map_err(|error| failed(&error))
}
