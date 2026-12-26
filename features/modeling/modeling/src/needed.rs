use engine_api::ecs::World;
use engine_api::{Assets, Task, Tasks};
use import_types::SourceFile;
use modeling_types::{FileContent, ModifierFiles};
use std::collections::{BTreeMap, BTreeSet};

/// Reads in the background the files that modifiers need.
#[derive(Default)]
pub(crate) struct NeededFiles {
    reading: BTreeMap<String, Task<FileContent>>,
    /// See [`Assets::files_revision`].
    files: u64,
}

impl NeededFiles {
    /// Uses what was read. Returns whether some file has something new.
    ///
    /// # Arguments
    ///
    /// * `world` - Where the modifiers find the files.
    pub fn take(&mut self, world: &World) -> bool {
        let Some(mut contents) = world.resource_mut::<ModifierFiles>() else {
            return false;
        };
        let mut has_new = false;
        self.reading.retain(|path, task| {
            let Some(result) = task.take() else {
                return true;
            };
            let content = result.unwrap_or_else(|error| FileContent::new(Err(error)));
            let known = contents.0.get(path);
            if known != Some(&content) {
                contents.0.insert(path.clone(), content);
                has_new = true;
            }
            false
        });
        has_new
    }

    /// Starts to read what is not there yet, and what may have changed. Forgets the files that
    /// nobody needs.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `needed` - The paths of the files, from the folder of the project.
    pub fn read(&mut self, world: &World, needed: &BTreeSet<&str>) {
        let resources = (
            world.resource::<Assets>(),
            world.resource::<Tasks>(),
            world.resource_mut::<ModifierFiles>(),
        );
        let (Some(assets), Some(tasks), Some(mut contents)) = resources else {
            return;
        };
        let revision = assets.files_revision();
        let may_have_changed = std::mem::replace(&mut self.files, revision) != revision;
        self.reading
            .retain(|path, _| needed.contains(path.as_str()));
        contents.0.retain(|path, _| needed.contains(path.as_str()));
        for path in needed {
            let is_there = contents.0.contains_key(*path) || self.reading.contains_key(*path);
            if is_there && !may_have_changed {
                continue;
            }
            let file = SourceFile::new(assets.folder.clone(), *path);
            let read = move || FileContent::new(file.read().map_err(|error| error.to_string()));
            self.reading.insert((*path).to_owned(), tasks.start(read));
        }
    }
}
