use egui::{ColorImage, TextureId};
use engine_api::ecs::World;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

/// Draws a small picture of a file, on another thread.
pub trait Thumbnail: Send + Sync {
    /// Where the file is on the disk, and the others that change the picture. It is drawn
    /// again when one of them changes.
    fn files(&self) -> Vec<PathBuf>;

    /// Prepares the picture.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be drawn, and tells why. The user then sees the icon of
    /// the file.
    fn draw(&self) -> Result<Drawing, String>;
}

/// What a [`Thumbnail`] gives.
pub enum Drawing {
    /// Of any size, but a large one takes a lot of memory for nothing.
    Picture(ColorImage),
    /// Fills an empty world, which is then drawn like a game. No system runs, so objects need
    /// their final place, and there must be a camera.
    Scene(Box<dyn FnOnce(&mut World) + Send>),
}

/// Pictures of the files of the project.
#[derive(Default)]
pub struct Thumbnails {
    known: HashMap<String, Known>,
    shown: HashSet<String>,
    wanted: HashMap<String, Box<dyn Thumbnail>>,
}

struct Known {
    /// `None` if it cannot be drawn.
    texture: Option<TextureId>,
    /// Otherwise files changed since.
    is_current: bool,
}

impl Thumbnails {
    /// The picture of a file, to call at each frame where it is shown. `None` until it
    /// is drawn, or if it cannot be.
    ///
    /// # Arguments
    ///
    /// * `path` - The file, from the folder of the assets.
    /// * `thumbnail` - Gives what draws it. Only called when a picture is needed.
    pub fn get(
        &mut self,
        path: &str,
        thumbnail: impl FnOnce() -> Option<Box<dyn Thumbnail>>,
    ) -> Option<TextureId> {
        self.shown.insert(path.to_owned());
        let known = self.known.get(path);
        let is_current = known.is_some_and(|known| known.is_current);
        if !is_current && !self.wanted.contains_key(path) {
            let thumbnail = thumbnail().map(|thumbnail| (path.to_owned(), thumbnail));
            self.wanted.extend(thumbnail);
        }
        known?.texture
    }
}

/// For the editor.
impl Thumbnails {
    /// The files that were shown since the last call.
    pub fn take_shown(&mut self) -> HashSet<String> {
        std::mem::take(&mut self.shown)
    }

    /// Those of them that must be drawn.
    pub fn take_wanted(&mut self) -> HashMap<String, Box<dyn Thumbnail>> {
        std::mem::take(&mut self.wanted)
    }

    /// Gives the picture of a file. For the editor.
    ///
    /// # Arguments
    ///
    /// * `path` - The file, from the folder of the assets.
    /// * `texture` - The picture. `None` for a file that cannot be drawn.
    pub fn set(&mut self, path: &str, texture: Option<TextureId>) {
        let known = Known {
            texture,
            is_current: true,
        };
        self.known.insert(path.to_owned(), known);
    }

    /// Draws a file again. The old picture stays meanwhile.
    ///
    /// # Arguments
    ///
    /// * `path` - The file, from the folder of the assets.
    pub fn outdate(&mut self, path: &str) {
        if let Some(known) = self.known.get_mut(path) {
            known.is_current = false;
        }
    }

    /// Draws every file again. The old pictures stay meanwhile.
    pub fn outdate_all(&mut self) {
        for known in self.known.values_mut() {
            known.is_current = false;
        }
    }

    /// Forgets the picture of a file.
    ///
    /// # Arguments
    ///
    /// * `path` - The file, from the folder of the assets.
    pub fn forget(&mut self, path: &str) {
        self.known.remove(path);
    }
}
