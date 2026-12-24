use editor_api::egui::ColorImage;
use editor_api::{Drawing, Thumbnail};
use std::path::PathBuf;

/// Shows an image as it is.
pub struct ImagePicture(pub PathBuf);

impl Thumbnail for ImagePicture {
    fn files(&self) -> Vec<PathBuf> {
        vec![self.0.clone()]
    }

    fn draw(&self) -> Result<Drawing, String> {
        let image = image::open(&self.0).map_err(|error| error.to_string())?;
        let image = image.into_rgba8();
        let size = [image.width(), image.height()].map(|side| side as usize);
        let image = ColorImage::from_rgba_unmultiplied(size, &image);
        Ok(Drawing::Picture(image))
    }
}
