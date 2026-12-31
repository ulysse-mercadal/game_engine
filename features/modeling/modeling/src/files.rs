use edit_mesh_types::{EditMesh, EditableMesh, StoredMesh};
use engine_api::ecs::{Resource, World};
use engine_api::{Assets, Task, Tasks};
use import_types::SourceFile;
use modeling_types::{MeshFile, MeshFiles};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

type ReadMesh = Result<EditMesh, String>;

/// The files that are read in the background, by path.
#[derive(Resource, Default)]
#[resource(id = "modeling.reading")]
pub(crate) struct Reading {
    tasks: BTreeMap<String, Reader>,
    /// See [`Assets::files_revision`].
    files: u64,
    /// The last mesh of the files that cannot be read anymore.
    lost: BTreeMap<String, Arc<EditMesh>>,
}

struct Reader {
    task: Task<ReadMesh>,
    /// What was known of the file when it started.
    known: Option<Arc<EditMesh>>,
    /// See [`Assets::files_revision`]. The file may have changed since.
    files: u64,
}

/// Keeps in memory the meshes of the files that objects use.
///
/// # Arguments
///
/// * `world` - The scene.
pub(crate) fn follow(world: &World) {
    let resources = (
        world.resource_mut::<Assets>(),
        world.resource::<Tasks>(),
        world.resource_mut::<MeshFiles>(),
        world.resource_mut::<Reading>(),
    );
    let (Some(mut assets), Some(tasks), Some(mut files), Some(mut reading)) = resources else {
        return;
    };
    let mut reader = FileReader {
        tasks: &tasks,
        assets: &mut assets,
        files: &mut files,
        reading: &mut reading,
    };
    let may_have_changed = reader.follow_disk();
    if may_have_changed {
        reader.follow_unused();
    }
    for object in world.query::<&EditableMesh>().iter() {
        if !object.path.is_empty() {
            reader.need(&object.path, may_have_changed);
        }
    }
    reader.take_meshes();
}

struct FileReader<'a> {
    tasks: &'a Tasks,
    assets: &'a mut Assets,
    files: &'a mut MeshFiles,
    reading: &'a mut Reading,
}

impl FileReader<'_> {
    /// Whether files may have changed since the last call. Those that could not be read are then
    /// tried again.
    fn follow_disk(&mut self) -> bool {
        let current = self.assets.files_revision();
        if std::mem::replace(&mut self.reading.files, current) == current {
            return false;
        }
        let files = &mut self.files.0;
        files.retain(|_, file| !matches!(file, MeshFile::Failed(_)));
        true
    }

    /// Reads again the files whose mesh is in memory, even those that no object uses now: one can use
    /// them again later.
    fn follow_unused(&mut self) {
        let meshes = self.assets.names::<StoredMesh>().into_iter();
        let read = meshes.filter(|path| self.known(path).is_some());
        let started = self.reading.tasks.keys().map(String::as_str);
        let paths: BTreeSet<_> = read.chain(started).map(str::to_owned).collect();
        for path in paths {
            self.need(&path, true);
        }
    }

    /// Reads a file if its mesh is not there, or if it may have changed.
    ///
    /// # Arguments
    ///
    /// * `path` - The file, from the folder of the project.
    /// * `may_have_changed` - Whether files changed since the last frame.
    fn need(&mut self, path: &str, may_have_changed: bool) {
        if let Some(reader) = self.reading.tasks.get(path) {
            if reader.files != self.reading.files {
                self.start(path);
            }
            return;
        }
        let is_missing = self.assets.get::<StoredMesh>(path).is_none();
        let has_failed = matches!(self.files.0.get(path), Some(MeshFile::Failed(_)));
        if !may_have_changed && (!is_missing || has_failed) {
            return;
        }
        if is_missing {
            self.files.0.insert(path.to_owned(), MeshFile::Reading);
        }
        self.start(path);
    }

    /// Reads a file in the background, instead of what is already reading it.
    ///
    /// # Arguments
    ///
    /// * `path` - The file, from the folder of the project.
    fn start(&mut self, path: &str) {
        let file = SourceFile::new(self.assets.folder.clone(), path);
        let reader = Reader {
            task: self.tasks.start(move || read(&file)),
            known: self.known(path),
            files: self.reading.files,
        };
        self.reading.tasks.insert(path.to_owned(), reader);
    }

    /// The mesh that the file had the last time.
    ///
    /// # Arguments
    ///
    /// * `path` - The file, from the folder of the project.
    fn known(&self, path: &str) -> Option<Arc<EditMesh>> {
        match self.files.0.get(path) {
            Some(MeshFile::Known(mesh)) => Some(mesh.clone()),
            _ => self.reading.lost.get(path).cloned(),
        }
    }

    /// Uses what was read. A file that was saved in the meantime is read again.
    fn take_meshes(&mut self) {
        let mut done = Vec::new();
        self.reading.tasks.retain(|path, reader| {
            let result = reader.task.take();
            let is_done = result.is_some();
            done.extend(result.map(|result| (path.clone(), reader.known.take(), result)));
            !is_done
        });
        for (path, known, result) in done {
            match is_same(known.as_ref(), self.known(&path).as_ref()) {
                true => self.take(&path, known, result.unwrap_or_else(Err)),
                false => self.start(&path),
            }
        }
    }

    /// Follows what a file has now. What was changed here stays.
    ///
    /// If the file has the same mesh, the one in memory stays, so that nothing is
    /// computed again. If it did not change, what is known of it stays too, so that undoing what
    /// was changed here gives what is on the disk.
    ///
    /// # Arguments
    ///
    /// * `path` - The file, from the folder of the project.
    /// * `known` - What it had before.
    /// * `mesh` - What was just read.
    fn take(&mut self, path: &str, known: Option<Arc<EditMesh>>, mesh: ReadMesh) {
        let current = self.assets.get::<StoredMesh>(path);
        let current = current.map(|mesh| mesh.0.clone());
        let is_changed_here = current.is_some() && !is_same(known.as_ref(), current.as_ref());
        self.reading.lost.remove(path);
        let file = match (mesh, current, known) {
            (Ok(mesh), Some(current), _) if *current == mesh => MeshFile::Known(current),
            (Ok(mesh), Some(_), Some(known)) if *known == mesh => MeshFile::Known(known),
            (Ok(mesh), ..) => {
                let mesh = Arc::new(mesh);
                if !is_changed_here {
                    self.assets.insert(path, StoredMesh(mesh.clone()));
                }
                MeshFile::Known(mesh)
            }
            (Err(error), _, known) => {
                let lost = known.map(|known| (path.to_owned(), known));
                self.reading.lost.extend(lost);
                MeshFile::Failed(error)
            }
        };
        self.files.0.insert(path.to_owned(), file);
    }
}

/// Reads a mesh.
///
/// # Arguments
///
/// * `file` - Where it is.
///
/// # Errors
///
/// Fails if the file cannot be read, or has something else.
fn read(file: &SourceFile) -> ReadMesh {
    let bytes = file.read().map_err(|error| error.to_string())?;
    EditMesh::from_bytes(&bytes).map_err(|error| error.to_string())
}

/// Whether two meshes are the same one in memory.
///
/// # Arguments
///
/// * `one` - A mesh, if there is one.
/// * `other` - The other one.
fn is_same(one: Option<&Arc<EditMesh>>, other: Option<&Arc<EditMesh>>) -> bool {
    match (one, other) {
        (Some(one), Some(other)) => Arc::ptr_eq(one, other),
        (None, None) => true,
        _ => false,
    }
}
