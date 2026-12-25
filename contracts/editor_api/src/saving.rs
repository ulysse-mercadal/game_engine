use crate::WorldView;

engine_api::extension_point! {
    /// Files that are written with the scene.
    pub SavedFiles("editor.saved_files"): dyn SavesFiles
}

/// Keeps what the user changed outside of the scene, such as an image that was painted. What
/// is changed by a [`Command`](engine_api::Command) counts as a change of the scene, so the
/// editor asks before the user loses it.
pub trait SavesFiles: Send + Sync {
    /// Called when the user saves the scene. Those that are the same on the disk are not
    /// written.
    fn files(&self, world: WorldView) -> Result<Vec<SavedFile>, String>;
}

pub struct SavedFile {
    /// From the folder of the assets.
    pub path: String,
    pub content: Vec<u8>,
}
