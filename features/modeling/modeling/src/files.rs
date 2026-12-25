use edit_mesh_types::{EditMesh, EditableMesh, StoredMesh};
use engine_api::ecs::{Resource, World};
use engine_api::{Assets, Task, Tasks};
use import_types::SourceFile;
use modeling_types::{MeshFile, MeshFiles};
use std::collections::BTreeMap;
use std::sync::Arc;

type ReadMesh = Result<EditMesh, String>;

/// The files that are read in the background, by path.
#[derive(Resource, Default)]
#[resource(id = "modeling.reading")]
pub(crate) struct Reading {
    tasks: BTreeMap<String, Task<ReadMesh>>,
    /// See [`Assets::files_revision`].
    files: u64,
}

/// Keeps in memory the meshes of the files that objects use.
///
/// # Arguments
///
/// * `world` - The world.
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
    let may_have_changed = reading.files != assets.files_revision();
    reading.files = assets.files_revision();
    if may_have_changed {
        files
            .0
            .retain(|_, file| !matches!(file, MeshFile::Failed(_)));
    }
    for object in world.query::<&EditableMesh>().iter() {
        let path = &object.path;
        if path.is_empty() || reading.tasks.contains_key(path) {
            continue;
        }
        let mesh = assets.get::<StoredMesh>(path);
        let has_failed = matches!(files.0.get(path), Some(MeshFile::Failed(_)));
        let is_wanted = may_have_changed || mesh.is_none() && !has_failed;
        if !is_wanted {
            continue;
        }
        if mesh.is_none() {
            files.0.insert(path.clone(), MeshFile::Reading);
        }
        let file = SourceFile::new(assets.folder.clone(), path);
        let task = tasks.start(move || read(&file));
        reading.tasks.insert(path.clone(), task);
    }
    reading.tasks.retain(|path, task| {
        let Some(mesh) = task.take() else {
            return true;
        };
        let mesh = mesh.unwrap_or_else(Err);
        take(&mut assets, &mut files, path, mesh);
        false
    });
}

/// Reads a mesh from its file.
///
/// # Arguments
///
/// * `file` - The file.
fn read(file: &SourceFile) -> ReadMesh {
    let bytes = file.read().map_err(|error| error.to_string())?;
    EditMesh::from_bytes(&bytes).map_err(|error| error.to_string())
}

/// Keeps what was read from a file. What was changed here stays, whatever the file has
/// now. So does a mesh that is the same as the one of the file: nothing is computed
/// again.
///
/// # Arguments
///
/// * `assets` - The meshes in memory.
/// * `files` - What is known of the files.
/// * `path` - The path of the file.
/// * `mesh` - The mesh that was read, or why it was not.
fn take(assets: &mut Assets, files: &mut MeshFiles, path: &str, mesh: ReadMesh) {
    let current = assets.get::<StoredMesh>(path).map(|mesh| mesh.0.clone());
    let is_changed_here = current.as_ref().is_some_and(|current| {
        let known = files.0.get(path);
        !matches!(known, Some(MeshFile::Known(known)) if Arc::ptr_eq(known, current))
    });
    let file = match (mesh, current) {
        (Ok(mesh), Some(current)) if *current == mesh => MeshFile::Known(current),
        (Ok(mesh), _) => {
            let mesh = Arc::new(mesh);
            if !is_changed_here {
                assets.insert(path, StoredMesh(mesh.clone()));
            }
            MeshFile::Known(mesh)
        }
        (Err(error), _) => MeshFile::Failed(error),
    };
    files.0.insert(path.to_owned(), file);
}
