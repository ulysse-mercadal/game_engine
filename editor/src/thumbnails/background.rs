//! What is done on other threads.

use super::SIDE;
use super::disk::{Kept, Look, stamp};
use editor_api::egui::ColorImage;
use editor_api::{Drawing, Thumbnail};
use engine_api::ecs::{World, catch_panic};
use image::RgbaImage;
use image::imageops::{self, FilterType};
use std::path::PathBuf;

pub type Fill = Box<dyn FnOnce(&mut World) + Send>;

/// What a picture is made from.
#[derive(Default)]
pub struct Origin {
    pub files: Vec<PathBuf>,
    /// See [`stamp`].
    pub stamp: Option<String>,
    pub kept: Option<Kept>,
}

pub enum Found {
    Picture(ColorImage),
    Scene(Fill),
}

/// Reads a picture from the disk, or draws it.
///
/// # Arguments
///
/// * `thumbnail` - What draws it.
/// * `look` - Where the pictures are kept. `None` to keep nothing.
pub fn find(thumbnail: &dyn Thumbnail, look: Option<&Look>) -> (Origin, Result<Found, String>) {
    let files = thumbnail.files();
    let stamp = stamp(&files);
    let kept = look.zip(stamp.as_deref());
    let kept = kept.map(|(look, stamp)| look.place(stamp));
    let origin = Origin { files, stamp, kept };
    let found = match origin.kept.as_ref().and_then(Kept::read) {
        Some(image) => Ok(Found::Picture(to_egui(&image))),
        None => draw(thumbnail, origin.kept.as_ref()),
    };
    (origin, found)
}

/// Draws a picture, or tells which scene shows it. A panic is a failure like another one, for
/// what the picture is made from not to be lost.
///
/// # Arguments
///
/// * `thumbnail` - What draws it.
/// * `kept` - Where to keep it on the disk. `None` to keep nothing.
fn draw(thumbnail: &dyn Thumbnail, kept: Option<&Kept>) -> Result<Found, String> {
    match catch_panic(|| thumbnail.draw())?? {
        Drawing::Scene(fill) => Ok(Found::Scene(fill)),
        Drawing::Picture(image) => {
            let image = fit(&image).ok_or("the picture is empty")?;
            Ok(Found::Picture(keep(&image, kept)))
        }
    }
}

/// Keeps what the card drew.
///
/// # Arguments
///
/// * `pixels` - The picture, with the red, the green, the blue and the opacity of each pixel.
/// * `kept` - Where to keep it on the disk. `None` to keep nothing.
///
/// # Errors
///
/// Fails if there are too few pixels.
pub fn finish(pixels: Vec<u8>, kept: Option<&Kept>) -> Result<Found, String> {
    let image = RgbaImage::from_raw(SIDE, SIDE, pixels);
    let image = image.ok_or("the card sent too few pixels")?;
    Ok(Found::Picture(keep(&image, kept)))
}

/// Keeps a picture on the disk. Returns it for egui.
///
/// # Arguments
///
/// * `image` - The picture.
/// * `kept` - Where to keep it on the disk. `None` to keep nothing.
fn keep(image: &RgbaImage, kept: Option<&Kept>) -> ColorImage {
    if let Some(kept) = kept {
        kept.write(image);
    }
    to_egui(image)
}

/// A picture for egui.
///
/// # Arguments
///
/// * `image` - The picture.
fn to_egui(image: &RgbaImage) -> ColorImage {
    let size = [image.width(), image.height()].map(|side| side as usize);
    ColorImage::from_rgba_unmultiplied(size, image)
}

/// Puts the whole picture in the middle of a square. A small one is made larger without
/// a blur, since it is often made of pixels that must stay sharp. `None` if it is
/// empty.
///
/// # Arguments
///
/// * `image` - The picture.
fn fit(image: &ColorImage) -> Option<RgbaImage> {
    let size = image.resolution().map(|side| side as u32);
    if size.contains(&0) {
        return None;
    }
    let pixels = image.pixels().iter();
    let pixels = pixels.flat_map(|pixel| pixel.to_srgba_unmultiplied());
    let image = RgbaImage::from_raw(size[0], size[1], pixels.collect())?;
    let largest = size[0].max(size[1]);
    let scaled = |side: u32| u64::from(side) * u64::from(SIDE) / u64::from(largest);
    let [width, height] = size.map(|side| scaled(side).max(1) as u32);
    let image = match largest < SIDE {
        true => imageops::resize(&image, width, height, FilterType::Nearest),
        false => imageops::thumbnail(&image, width, height),
    };
    let mut square = RgbaImage::new(SIDE, SIDE);
    let [left, top] = [width, height].map(|side| i64::from((SIDE - side) / 2));
    imageops::replace(&mut square, &image, left, top);
    Some(square)
}

#[cfg(test)]
mod tests {
    use super::super::disk::Folder;
    use super::*;
    use editor_api::egui::Color32;
    use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

    #[test]
    fn a_picture_keeps_its_proportions() {
        for size in [[400, 200], [2, 1]] {
            let image = ColorImage::filled(size, Color32::RED);
            let square = fit(&image).unwrap();
            assert_eq!(square.dimensions(), (SIDE, SIDE));
            assert_eq!(square.get_pixel(SIDE / 2, SIDE / 2).0, [255, 0, 0, 255]);
            assert_eq!(square.get_pixel(SIDE / 2, SIDE / 4 - 2).0[3], 0);
        }
        assert!(fit(&ColorImage::filled([0, 4], Color32::RED)).is_none());
    }

    struct Fake {
        file: PathBuf,
        drawn: AtomicU32,
    }

    impl Thumbnail for Fake {
        fn files(&self) -> Vec<PathBuf> {
            vec![self.file.clone()]
        }

        fn draw(&self) -> Result<Drawing, String> {
            self.drawn.fetch_add(1, Relaxed);
            Ok(Drawing::Picture(ColorImage::filled([4, 4], Color32::RED)))
        }
    }

    #[test]
    fn a_picture_is_drawn_again_when_what_it_is_made_from_changes() {
        let place = tempfile::tempdir().unwrap();
        let path = |name: &str| place.path().join(name);
        let write = |name: &str, content: &str| std::fs::write(path(name), content).unwrap();
        write("a.png", "a");
        write("light.wgsl", "a");
        let fake = Fake {
            file: path("a.png"),
            drawn: AtomicU32::new(0),
        };
        let drawn = |pipeline: &str| {
            let folder = Folder {
                path: path("kept"),
                assets: place.path().to_owned(),
                libraries: path("libraries"),
            };
            folder.remove_old();
            let look = Look::new(folder, pipeline.to_owned());
            assert!(find(&fake, Some(&look)).1.is_ok());
            fake.drawn.load(Relaxed)
        };
        assert_eq!([drawn("one"), drawn("one")], [1, 1]);
        write("a.png", "ab");
        assert_eq!([drawn("one"), drawn("one")], [2, 2]);
        write("light.wgsl", "ab");
        assert_eq!([drawn("one"), drawn("one")], [3, 3]);
        assert_eq!([drawn("two"), drawn("one")], [4, 4]);
    }
    struct Broken(PathBuf);

    impl Thumbnail for Broken {
        fn files(&self) -> Vec<PathBuf> {
            vec![self.0.clone()]
        }

        fn draw(&self) -> Result<Drawing, String> {
            panic!("it is broken")
        }
    }

    /// It is then drawn again once its file changes, and not before.
    #[test]
    fn a_picture_whose_code_panics_still_has_its_files() {
        let place = tempfile::tempdir().unwrap();
        let file = place.path().join("a.png");
        std::fs::write(&file, "a").unwrap();
        let (origin, found) = find(&Broken(file.clone()), None);
        assert!(found.is_err());
        let files = [file];
        assert_eq!(origin.files, files);
        assert!(origin.stamp.is_some());
        assert_eq!(origin.stamp, stamp(&files));
    }
}
