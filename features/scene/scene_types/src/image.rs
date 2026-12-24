use std::sync::Arc;

/// Pixels to put on a surface. Whether they are colors or plain numbers depends on
/// what the material does with them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    size: [u32; 2],
    /// Shared by the images that only differ by how they are repeated.
    pixels: Arc<[u8]>,
    /// What is outside of the image, along each side.
    pub wrap: [Wrap; 2],
    pub filter: Filter,
}

engine_api::asset!(Image, "scene.image");

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Wrap {
    #[default]
    Repeat,
    Mirror,
    /// The pixels of the border go on forever.
    Clamp,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Filter {
    #[default]
    Smooth,
    /// Keeps pixels visible when they are larger than those of the screen.
    Pixelated,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("an image of {width}x{height} cannot have {bytes} bytes")]
pub struct ImageError {
    width: u32,
    height: u32,
    bytes: usize,
}

impl Image {
    /// `pixels` holds red, green, blue and alpha, row by row from the top.
    pub fn new(size: [u32; 2], pixels: impl Into<Arc<[u8]>>) -> Result<Self, ImageError> {
        let pixels = pixels.into();
        let [width, height] = size;
        let expected = u64::from(width) * u64::from(height) * 4;
        if expected == 0 || expected != pixels.len() as u64 {
            let bytes = pixels.len();
            return Err(ImageError {
                width,
                height,
                bytes,
            });
        }
        Ok(Self {
            size,
            pixels,
            wrap: [Wrap::default(); 2],
            filter: Filter::default(),
        })
    }

    pub fn size(&self) -> [u32; 2] {
        self.size
    }

    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }
}
