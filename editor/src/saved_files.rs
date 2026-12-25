//! What plugins keep outside of the scene, see [`SavesFiles`].

use crate::Editor;
use crate::project_files::{inside, write_whole};
use editor_api::{SavedFile, SavedFiles, SavesFiles, WorldView};
use engine_api::SharedExtension;
use project::ProjectError;
use std::path::Path;

impl Editor {
    pub(crate) fn save_files(&mut self) -> Result<(), ProjectError> {
        for saver in self.savers() {
            let files = saver.try_call(|saver| saver.files(WorldView::new(self.world())));
            let files = files.flatten();
            let files = files.map_err(|error| ProjectError::new(&self.file.folder, error))?;
            for file in &files {
                self.save_file(file)?;
            }
            saver.call(|saver| saver.saved(self.world_mut(), &files));
        }
        Ok(())
    }

    /// Writes what the game does not have to compute.
    ///
    /// # Arguments
    ///
    /// * `scene` - The file of the scene, from the folder of the project.
    pub(crate) fn save_computed(&mut self, scene: &Path) -> Result<(), ProjectError> {
        for saver in self.savers() {
            let files = saver.try_call(|saver| saver.computed(self.world(), scene));
            let files = files.flatten();
            let files = files.map_err(|error| ProjectError::new(&self.file.folder, error))?;
            files.iter().try_for_each(|file| self.save_file(file))?;
        }
        Ok(())
    }

    /// Writes a file, unless the disk already has the same.
    ///
    /// # Arguments
    ///
    /// * `file` - The file.
    fn save_file(&self, file: &SavedFile) -> Result<(), ProjectError> {
        let folder = &self.file.folder;
        let path = inside(folder, &file.path);
        let path = path.map_err(|error| ProjectError::new(Path::new(&file.path), error))?;
        let full = folder.join(path);
        if std::fs::read(&full).is_ok_and(|old| old == file.content) {
            return Ok(());
        }
        let written = write_whole(&full, &file.content);
        written.map_err(|error| ProjectError::new(&full, error))
    }

    /// The changes that were not saved are lost.
    pub(crate) fn forget_files(&mut self) {
        for saver in self.savers() {
            saver.call(|saver| saver.forget_changes(self.world_mut()));
        }
    }

    /// What plugins save.
    pub(crate) fn savers(&self) -> Vec<SharedExtension<dyn SavesFiles>> {
        let savers = self.panels.extensions().get::<SavedFiles>();
        savers.map(|saver| saver.share()).collect()
    }
}
