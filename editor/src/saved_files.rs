//! What plugins keep outside of the scene, see [`SavesFiles`](editor_api::SavesFiles).

use crate::Editor;
use crate::panels::Saver;
use crate::project_files::{inside, write_inside};
use editor_api::ui_kit::tr_with;
use editor_api::{Level, SavedFile, WorldView};
use project::ProjectError;
use std::path::Path;

impl Editor {
    pub(crate) fn save_files(&mut self) -> Result<(), ProjectError> {
        for saver in self.panels.savers() {
            let files = saver
                .item
                .try_call(|item| item.files(WorldView::new(self.world())));
            let Some(files) = self.write_files(&saver, files.flatten())? else {
                continue;
            };
            saver.item.call(|item| item.saved(self.world_mut(), &files));
        }
        Ok(())
    }

    /// Writes what the game does not have to compute.
    ///
    /// # Arguments
    ///
    /// * `scene` - The file of the scene, from the folder of the project.
    pub(crate) fn save_computed(&mut self, scene: &Path) -> Result<(), ProjectError> {
        for saver in self.panels.savers() {
            let files = saver
                .item
                .try_call(|item| item.computed(self.world(), scene));
            self.write_files(&saver, files.flatten())?;
        }
        Ok(())
    }

    /// Writes the files of a plugin, and returns them. `None` if they are not written because
    /// the plugin stopped: the user is told, and the rest can still be saved.
    ///
    /// # Arguments
    ///
    /// * `saver` - What gave the files.
    /// * `files` - The files, or why there are none.
    fn write_files(
        &mut self,
        saver: &Saver,
        files: Result<Vec<SavedFile>, String>,
    ) -> Result<Option<Vec<SavedFile>>, ProjectError> {
        let files = files.map_err(|error| ProjectError::new(&self.file.folder, error));
        let written = files.and_then(|files| {
            files.iter().try_for_each(|file| self.save_file(file))?;
            Ok(files)
        });
        match written {
            Err(error) if saver.is_stopped => {
                let names = [
                    ("id", &saver.plugin as _),
                    ("error", &error.to_string() as _),
                ];
                let text = tr_with(
                    "The files of {id}, which stopped, are not saved: {error}",
                    &names,
                );
                self.messages.add(Level::Error, saver.plugin, text);
                Ok(None)
            }
            written => written.map(Some),
        }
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
        let full = folder.join(&path);
        if std::fs::read(&full).is_ok_and(|old| old == file.content) {
            return Ok(());
        }
        let written = write_inside(folder, &path, &file.content);
        written.map_err(|error| ProjectError::new(&full, error))
    }

    /// The changes that were not saved are lost.
    pub(crate) fn forget_files(&mut self) {
        for saver in self.panels.savers() {
            saver
                .item
                .call(|item| item.forget_changes(self.world_mut()));
        }
    }
}
