use crate::WorldView;
use engine_api::ecs::World;
use std::path::Path;

engine_api::extension_point! {
    /// Files that are written with the scene.
    pub SavedFiles("editor.saved_files"): dyn SavesFiles
}

/// Keeps what the user changed outside of the scene, such as an image that was painted. What
/// is changed by a [`Command`](engine_api::Command) counts as a change of the scene, so the
/// editor asks before the user loses it.
pub trait SavesFiles: Send + Sync {
    /// What to write on the disk. Called when the user saves the scene. Those that are
    /// the same on the disk are not written.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    ///
    /// # Errors
    ///
    /// Fails if something cannot be saved. Tells why.
    fn files(&self, world: WorldView) -> Result<Vec<SavedFile>, String>;

    /// What a game would have to compute for the scene, so that it only has to read it. Called
    /// each time the scene is saved, even if nothing changed.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene, as it is saved.
    /// * `scene` - Its file, from the folder of the assets.
    ///
    /// # Errors
    ///
    /// Fails if something cannot be computed. The scene is saved anyway.
    fn computed(&self, world: &World, scene: &Path) -> Result<Vec<SavedFile>, String> {
        _ = (world, scene);
        Ok(Vec::new())
    }

    /// Tells that everything that [`files`](Self::files) gave is on the disk.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `files` - Everything that [`files`](Self::files) gave, even what was already the
    ///   same on the disk.
    fn saved(&self, world: &mut World, files: &[SavedFile]) {
        _ = (world, files);
    }

    /// Gives what is not on the disk yet to a game that starts with a copy of the scene, since it
    /// reads the files of the project.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `game` - The world of the game, which has the scene but did not read any file.
    fn lend(&self, world: WorldView, game: &mut World) {
        _ = (world, game);
    }

    /// Goes back to what is on the disk, when the user leaves the scene without saving.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    fn forget_changes(&self, world: &mut World) {
        _ = world;
    }
}

pub struct SavedFile {
    /// From the folder of the assets.
    pub path: String,
    pub content: Vec<u8>,
}
