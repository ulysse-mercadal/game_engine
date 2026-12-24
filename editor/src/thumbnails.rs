//! Draws the pictures of files, a few at a time, and keeps them on the disk.

mod disk;

use crate::Editor;
use crate::views::Views;
pub use disk::Folder;
use disk::Kept;
use editor_api::egui::{ColorImage, Context, TextureHandle, TextureOptions};
use editor_api::{Drawing, Thumbnail};
use engine_api::ecs::World;
use engine_api::{Assets, Extensions, Task, Tasks};
use image::RgbaImage;
use image::imageops::{self, FilterType};
use render::Readback;
use std::collections::HashMap;

/// In pixels, twice the size on a common screen.
const SIDE: u32 = 180;
/// Files that are read at once: each can take a lot of memory.
const MOST_AT_ONCE: usize = 4;
/// Pictures in memory. The ones that were not shown for the longest time go first.
const MOST_KEPT: usize = 512;

/// Turns the files that panels show into textures.
#[derive(Default)]
pub struct Artist {
    /// Not those of the engine, which a game waits for.
    tasks: Tasks,
    folder: Option<Folder>,
    /// Removes the old pictures.
    _cleaning: Option<Task<()>>,
    works: HashMap<String, Work>,
    pictures: HashMap<String, Picture>,
    /// Versions of the files and of the plugins that everything was drawn with.
    versions: Versions,
    frame: u64,
}

/// Of the files, of the plugins of the engine, and of those of the editor.
type Versions = [Option<u64>; 3];

struct Picture {
    /// Frees the texture at the end. `None` if it cannot be drawn.
    _texture: Option<TextureHandle>,
    last_shown: u64,
}

/// What is being drawn.
enum Work {
    InBackground(Task<Result<Found, String>>),
    /// Waits for its turn on the card.
    Scene(Fill, Option<Kept>),
    Drawing(Readback, Option<Kept>),
}

type Fill = Box<dyn FnOnce(&mut World) + Send>;

/// What a piece of work becomes at the next frame.
enum Step {
    Goes(Work),
    /// `None` if it cannot be drawn.
    Ends(Option<ColorImage>),
}

enum Found {
    Picture(ColorImage),
    /// With where to keep the picture.
    Scene(Fill, Option<Kept>),
}

impl Editor {
    /// Keeps the pictures of files on the disk, for the next time that the editor is opened.
    pub fn keep_thumbnails(&mut self, folder: Folder) {
        let cleaned = folder.clone();
        let cleaning = self.artist.tasks.start(move || cleaned.remove_old());
        self.artist._cleaning = Some(cleaning);
        self.artist.folder = Some(folder);
    }

    /// Goes on with what the panels want.
    pub(crate) fn draw_thumbnails(&mut self, ctx: &Context) {
        let artist = &mut self.artist;
        let world = self.engine.world();
        artist.frame += 1;
        let versions = versions(world, self.panels.extensions());
        if artist.versions != versions {
            artist.versions = versions;
            artist.works.clear();
            self.thumbnails.outdate();
        }
        for (path, thumbnail) in self.thumbnails.take_wanted() {
            artist.start(path, thumbnail);
        }
        for (path, image) in artist.go_on(world, self.views.as_mut()) {
            let load = |image| ctx.load_texture(&path, image, TextureOptions::LINEAR);
            let texture = image.map(load);
            self.thumbnails
                .set(&path, texture.as_ref().map(TextureHandle::id));
            let last_shown = artist.frame;
            let picture = Picture {
                _texture: texture,
                last_shown,
            };
            artist.pictures.insert(path, picture);
        }
        for path in self.thumbnails.take_shown() {
            if let Some(picture) = artist.pictures.get_mut(&path) {
                picture.last_shown = artist.frame;
            }
        }
        for path in artist.forget_oldest() {
            self.thumbnails.forget(&path);
        }
        if !artist.works.is_empty() {
            ctx.request_repaint_after(crate::editor::TASKS_PERIOD);
        }
    }
}

fn versions(world: &World, editor: &Extensions) -> Versions {
    let files = world.resource::<Assets>();
    let engine = world.resource::<Extensions>();
    [
        files.map(|assets| assets.files_revision()),
        engine.map(|extensions| extensions.changes()),
        Some(editor.changes()),
    ]
}

impl Artist {
    /// The others are asked for again at the next frame, if they are still shown.
    fn start(&mut self, path: String, thumbnail: Box<dyn Thumbnail>) {
        if self.works.len() >= MOST_AT_ONCE || self.works.contains_key(&path) {
            return;
        }
        let folder = self.folder.clone();
        let task = self.tasks.start(move || find(&*thumbnail, folder.as_ref()));
        self.works.insert(path, Work::InBackground(task));
    }

    /// Returns what is finished, without an image for what cannot be drawn.
    fn go_on(
        &mut self,
        world: &World,
        mut views: Option<&mut Views>,
    ) -> Vec<(String, Option<ColorImage>)> {
        let mut finished = Vec::new();
        for (path, work) in std::mem::take(&mut self.works) {
            let step = match work {
                Work::InBackground(task) => look_at(task),
                // A single scene for each frame, for the window to stay fluid.
                Work::Scene(fill, kept) => match views.take() {
                    Some(views) => match views.draw_apart(world, fill, SIDE) {
                        Ok(readback) => Step::Goes(Work::Drawing(readback, kept)),
                        Err(_) => Step::Ends(None),
                    },
                    None => Step::Goes(Work::Scene(fill, kept)),
                },
                Work::Drawing(readback, kept) => match readback.take() {
                    Some(Ok(pixels)) => Step::Goes(self.keep(pixels, kept)),
                    Some(Err(_)) => Step::Ends(None),
                    None => Step::Goes(Work::Drawing(readback, kept)),
                },
            };
            match step {
                Step::Goes(work) => _ = self.works.insert(path, work),
                Step::Ends(image) => finished.push((path, image)),
            }
        }
        finished
    }

    fn keep(&self, pixels: Vec<u8>, kept: Option<Kept>) -> Work {
        Work::InBackground(self.tasks.start(move || {
            let image = RgbaImage::from_raw(SIDE, SIDE, pixels);
            let image = image.ok_or("the card sent too few pixels")?;
            if let Some(kept) = kept {
                kept.write(&image);
            }
            Ok(Found::Picture(to_egui(&image)))
        }))
    }

    fn forget_oldest(&mut self) -> Vec<String> {
        let excess = self.pictures.len().saturating_sub(MOST_KEPT);
        if excess == 0 {
            return Vec::new();
        }
        let mut oldest: Vec<_> = self.pictures.iter().collect();
        oldest.sort_by_key(|(_, picture)| picture.last_shown);
        let oldest = oldest.into_iter().take(excess);
        let oldest: Vec<_> = oldest.map(|(path, _)| path.clone()).collect();
        for path in &oldest {
            self.pictures.remove(path);
        }
        oldest
    }
}

fn look_at(task: Task<Result<Found, String>>) -> Step {
    match task.take() {
        Some(Ok(Ok(Found::Picture(image)))) => Step::Ends(Some(image)),
        Some(Ok(Ok(Found::Scene(fill, kept)))) => Step::Goes(Work::Scene(fill, kept)),
        Some(Ok(Err(_)) | Err(_)) => Step::Ends(None),
        None => Step::Goes(Work::InBackground(task)),
    }
}

/// Reads a picture from the disk, or draws it.
fn find(thumbnail: &dyn Thumbnail, folder: Option<&Folder>) -> Result<Found, String> {
    let kept = folder.and_then(|folder| folder.place(&thumbnail.files(), SIDE));
    if let Some(image) = kept.as_ref().and_then(|kept| kept.read(SIDE)) {
        return Ok(Found::Picture(to_egui(&image)));
    }
    match thumbnail.draw()? {
        Drawing::Scene(fill) => Ok(Found::Scene(fill, kept)),
        Drawing::Picture(image) => {
            let image = fit(&image).ok_or("the picture is empty")?;
            if let Some(kept) = kept {
                kept.write(&image);
            }
            Ok(Found::Picture(to_egui(&image)))
        }
    }
}

fn to_egui(image: &RgbaImage) -> ColorImage {
    let size = [image.width(), image.height()].map(|side| side as usize);
    ColorImage::from_rgba_unmultiplied(size, image)
}

/// Puts the whole picture in the middle of a square.
fn fit(image: &ColorImage) -> Option<RgbaImage> {
    let size = image.resolution().map(|side| side as u32);
    let pixels = image.pixels().iter();
    let pixels = pixels.flat_map(|pixel| pixel.to_srgba_unmultiplied());
    let image = RgbaImage::from_raw(size[0], size[1], pixels.collect())?;
    let largest = size[0].max(size[1]);
    if size.contains(&0) {
        return None;
    }
    let scaled = |side: u32| (side * SIDE / largest).max(1);
    let [width, height] = size.map(scaled);
    // Small pictures are often made of pixels that must stay sharp.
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
    use super::*;
    use editor_api::egui::Color32;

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

    #[test]
    fn a_picture_is_drawn_once_for_the_same_files() {
        struct Fake(std::path::PathBuf, std::sync::atomic::AtomicU32);
        impl Thumbnail for Fake {
            fn files(&self) -> Vec<std::path::PathBuf> {
                vec![self.0.clone()]
            }
            fn draw(&self) -> Result<Drawing, String> {
                self.1.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                Ok(Drawing::Picture(ColorImage::filled([4, 4], Color32::RED)))
            }
        }
        let place = tempfile::tempdir().unwrap();
        let file = place.path().join("a.png");
        std::fs::write(&file, "a").unwrap();
        let folder = Folder {
            path: place.path().join("kept"),
            pipeline: file.clone(),
        };
        let mut fake = Fake(file.clone(), Default::default());
        for _ in 0..2 {
            assert!(find(&fake, Some(&folder)).is_ok());
        }
        assert_eq!(*fake.1.get_mut(), 1);
        std::fs::write(&file, "ab").unwrap();
        assert!(find(&fake, Some(&folder)).is_ok());
        assert_eq!(*fake.1.get_mut(), 2);
        folder.remove_old();
        assert_eq!(std::fs::read_dir(&folder.path).unwrap().count(), 2);
    }
}
