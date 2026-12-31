//! Draws the pictures of files, a few at a time, and keeps them on the disk.

mod background;
mod disk;

pub use disk::Folder;

use crate::Editor;
use crate::editor::TASKS_PERIOD;
use crate::views::Views;
use background::{Fill, Found, Origin, find, finish};
use disk::{Look, stamp};
use editor_api::Thumbnail;
use editor_api::egui::{ColorImage, Context, TextureHandle, TextureOptions};
use engine_api::ecs::World;
use engine_api::{Assets, Extensions, Task, Tasks};
use render::Readback;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// In pixels, twice the size on a common screen.
const SIDE: u32 = 180;
/// Files that are read at once: each can take a lot of memory.
const MOST_AT_ONCE: usize = 4;
/// Pictures in memory. The ones that were not shown for the longest time go first.
const MOST_KEPT: usize = 512;
/// How often to look whether another program changed a file.
const CHECK_PERIOD: Duration = Duration::from_secs(2);

/// Turns the files that panels show into textures.
#[derive(Default)]
pub struct Artist {
    /// Not those of the engine, which a game waits for.
    tasks: Tasks,
    folder: Option<Folder>,
    /// Removes the old pictures.
    _cleaning: Option<Task<()>>,
    look: Option<Arc<Look>>,
    versions: Versions,
    works: HashMap<String, Work>,
    pictures: HashMap<String, Picture>,
    check: Option<Task<Vec<String>>>,
    last_check: Option<Instant>,
    frame: u64,
}

/// Of the files, of the plugins of the engine, and of those of the editor.
type Versions = [Option<u64>; 3];

struct Picture {
    /// Frees the texture at the end. `None` if it cannot be drawn.
    _texture: Option<TextureHandle>,
    origin: Origin,
    last_shown: u64,
}

/// What is being drawn.
enum Work {
    InBackground(Task<(Origin, Result<Found, String>)>),
    /// Waits for its turn on the card.
    Scene(Fill, Origin),
    Drawing(Readback, Origin),
}

/// What a piece of work becomes at the next frame.
enum Step {
    Goes(Work),
    /// Without an image, it cannot be drawn.
    Ends(Origin, Option<ColorImage>),
}

impl Editor {
    /// Keeps the pictures of files on the disk, for the next time that the editor is opened.
    ///
    /// # Arguments
    ///
    /// * `folder` - Where to keep them.
    pub fn keep_thumbnails(&mut self, folder: Folder) {
        let cleaned = folder.clone();
        let cleaning = self.artist.tasks.start(move || cleaned.remove_old());
        self.artist._cleaning = Some(cleaning);
        self.artist.folder = Some(folder);
    }

    /// Goes on with what the panels want.
    ///
    /// The panels are already drawn when some are finished, and may want others, so the
    /// window is drawn again.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    pub(crate) fn draw_thumbnails(&mut self, ctx: &Context) {
        let artist = &mut self.artist;
        let world = self.engine.world();
        artist.frame += 1;
        let versions = versions(world, self.panels.extensions());
        if artist.versions != versions {
            artist.start_again(versions, self.views.as_ref());
            self.thumbnails.outdate_all();
        }
        for path in self.thumbnails.take_shown() {
            if let Some(picture) = artist.pictures.get_mut(&path) {
                picture.last_shown = artist.frame;
            }
        }
        for path in artist.find_changed() {
            self.thumbnails.outdate(&path);
        }
        for (path, thumbnail) in self.thumbnails.take_wanted() {
            artist.start(path, thumbnail);
        }
        let finished = artist.go_on(world, self.views.as_mut());
        if !finished.is_empty() {
            ctx.request_repaint();
        }
        for (path, origin, image) in finished {
            let load = |image| ctx.load_texture(&path, image, TextureOptions::LINEAR);
            let texture = image.map(load);
            let shown = texture.as_ref().map(TextureHandle::id);
            self.thumbnails.set(&path, shown);
            let picture = Picture {
                _texture: texture,
                origin,
                last_shown: artist.frame,
            };
            artist.pictures.insert(path, picture);
        }
        for path in artist.forget_oldest() {
            self.thumbnails.forget(&path);
        }
        if !artist.is_idle() {
            ctx.request_repaint_after(TASKS_PERIOD);
        }
    }
}

/// What changes when the pictures may look different.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `editor` - What the plugins of the editor give.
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
    fn is_idle(&self) -> bool {
        self.works.is_empty() && self.check.is_none()
    }

    /// Forgets what is being drawn, since everything may look different.
    ///
    /// # Arguments
    ///
    /// * `versions` - What changes with the look of the pictures.
    /// * `views` - What draws the scenes. `None` without a graphics card.
    fn start_again(&mut self, versions: Versions, views: Option<&Views>) {
        self.versions = versions;
        self.works.clear();
        let pipeline = views.and_then(|views| views.pipeline_text().ok());
        let look = self.folder.clone().zip(pipeline);
        let look = look.map(|(folder, pipeline)| Look::new(folder, pipeline));
        self.look = look.map(Arc::new);
    }

    /// The files that are shown and that another program changed. A picture that does not know
    /// what it is made from is not looked at.
    fn find_changed(&mut self) -> Vec<String> {
        if let Some(changed) = self.check.as_ref().and_then(Task::take) {
            self.check = None;
            return changed.unwrap_or_default();
        }
        let is_recent = |last: Instant| last.elapsed() < CHECK_PERIOD;
        if self.check.is_none() && !self.last_check.is_some_and(is_recent) {
            self.last_check = Some(Instant::now());
            let shown = self.pictures.iter();
            let shown = shown.filter(|(_, picture)| {
                picture.last_shown == self.frame && !picture.origin.files.is_empty()
            });
            let shown = shown.map(|(path, Picture { origin, .. })| {
                (path.clone(), origin.files.clone(), origin.stamp.clone())
            });
            let shown: Vec<_> = shown.collect();
            self.check = Some(self.tasks.start(move || {
                let changed = shown
                    .into_iter()
                    .filter(|(_, files, old)| stamp(files) != *old);
                changed.map(|(path, ..)| path).collect()
            }));
        }
        Vec::new()
    }

    /// Starts a picture. If there are too many of them, it is asked for again at the
    /// next frame, if it is still shown.
    ///
    /// # Arguments
    ///
    /// * `path` - The file that it shows.
    /// * `thumbnail` - What draws it.
    fn start(&mut self, path: String, thumbnail: Box<dyn Thumbnail>) {
        if self.works.len() >= MOST_AT_ONCE || self.works.contains_key(&path) {
            return;
        }
        let look = self.look.clone();
        let task = self.tasks.start(move || find(&*thumbnail, look.as_deref()));
        self.works.insert(path, Work::InBackground(task));
    }

    /// Goes on with the pictures. Returns those that are finished. A single scene is
    /// drawn at each frame, for the window to stay fluid.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene of the editor, for its plugins that draw. It is not what is
    ///   drawn.
    /// * `views` - What draws the scenes. `None` without a graphics card.
    fn go_on(
        &mut self,
        world: &World,
        mut views: Option<&mut Views>,
    ) -> Vec<(String, Origin, Option<ColorImage>)> {
        let mut finished = Vec::new();
        let mut has_drawn = false;
        for (path, work) in std::mem::take(&mut self.works) {
            let step = match work {
                Work::InBackground(task) => look_at(task),
                Work::Scene(fill, origin) if has_drawn => Step::Goes(Work::Scene(fill, origin)),
                Work::Scene(fill, origin) => {
                    has_drawn = true;
                    draw_scene(world, views.as_deref_mut(), fill, origin)
                }
                Work::Drawing(readback, origin) => self.look_at_card(readback, origin),
            };
            match step {
                Step::Goes(work) => _ = self.works.insert(path, work),
                Step::Ends(origin, image) => finished.push((path, origin, image)),
            }
        }
        if self.works.is_empty()
            && let Some(views) = views
        {
            views.free_apart();
        }
        finished
    }

    /// Goes on with a picture that the graphics card draws.
    ///
    /// # Arguments
    ///
    /// * `readback` - The picture, once it is drawn.
    /// * `origin` - Where it comes from.
    fn look_at_card(&self, readback: Readback, origin: Origin) -> Step {
        match readback.take() {
            Some(Ok(pixels)) => Step::Goes(Work::InBackground(self.tasks.start(move || {
                let found = finish(pixels, origin.kept.as_ref());
                (origin, found)
            }))),
            Some(Err(_)) => Step::Ends(origin, None),
            None => Step::Goes(Work::Drawing(readback, origin)),
        }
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

/// Goes on with what is done in the background.
///
/// # Arguments
///
/// * `task` - The work.
fn look_at(task: Task<(Origin, Result<Found, String>)>) -> Step {
    match task.take() {
        Some(Ok((origin, Ok(Found::Picture(image))))) => Step::Ends(origin, Some(image)),
        Some(Ok((origin, Ok(Found::Scene(fill))))) => Step::Goes(Work::Scene(fill, origin)),
        Some(Ok((origin, Err(_)))) => Step::Ends(origin, None),
        Some(Err(_)) => Step::Ends(Origin::default(), None),
        None => Step::Goes(Work::InBackground(task)),
    }
}

/// Starts to draw a scene. Without a card to draw with, there is no picture.
///
/// # Arguments
///
/// * `world` - The scene of the editor, for its plugins that draw. It is not what is drawn.
/// * `views` - What draws it. `None` without a graphics card.
/// * `fill` - Puts what to show in an empty world.
/// * `origin` - Where it comes from.
fn draw_scene(world: &World, views: Option<&mut Views>, fill: Fill, origin: Origin) -> Step {
    let drawn = views.and_then(|views| views.draw_apart(world, fill, SIDE).ok());
    match drawn {
        Some(readback) => Step::Goes(Work::Drawing(readback, origin)),
        None => Step::Ends(origin, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Such as the one of a plugin that panics before it tells its files.
    #[test]
    fn a_picture_without_files_is_not_drawn_again() {
        let mut artist = Artist::default();
        let picture = Picture {
            _texture: None,
            origin: Origin::default(),
            last_shown: artist.frame,
        };
        artist.pictures.insert("a.png".to_owned(), picture);
        assert!(artist.find_changed().is_empty());
        artist.tasks.wait();
        assert!(artist.check.is_some());
        assert_eq!(artist.find_changed(), Vec::<String>::new());
    }
}
