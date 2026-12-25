use editor_api::egui::ColorImage;
use editor_api::{Drawing, Thumbnail};
use image::{DynamicImage, ImageReader, ImageResult, Limits};
use std::path::{Path, PathBuf};

/// Along each side, more than what is shown.
const MOST_PIXELS: u32 = 512;
/// Of an image that is read, in bytes: several are read at once.
const MOST_MEMORY: u64 = 256 * 1024 * 1024;

/// Shows an image as it is.
pub struct ImagePicture(pub PathBuf);

impl Thumbnail for ImagePicture {
    fn files(&self) -> Vec<PathBuf> {
        vec![self.0.clone()]
    }

    /// The image is made smaller first, before it becomes even larger in memory.
    fn draw(&self) -> Result<Drawing, String> {
        let image = decode(&self.0).map_err(|error| error.to_string())?;
        let image = match image.width().max(image.height()) > MOST_PIXELS {
            true => image.thumbnail(MOST_PIXELS, MOST_PIXELS),
            false => image,
        };
        let image = image.into_rgba8();
        let size = [image.width(), image.height()].map(|side| side as usize);
        let image = ColorImage::from_rgba_unmultiplied(size, &image);
        Ok(Drawing::Picture(image))
    }
}

/// Reads an image whatever its name says, since many images have the wrong one.
///
/// # Arguments
///
/// * `path` - The file.
fn decode(path: &Path) -> ImageResult<DynamicImage> {
    let mut reader = ImageReader::open(path)?.with_guessed_format()?;
    let mut limits = Limits::default();
    limits.max_alloc = Some(MOST_MEMORY);
    reader.limits(limits);
    reader.decode()
}
