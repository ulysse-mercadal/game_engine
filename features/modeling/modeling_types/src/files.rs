use edit_mesh_types::{EditMesh, EditableMesh, StoredMesh};
use engine_api::Assets;
use engine_api::ecs::{Query, Resource};
use std::collections::BTreeMap;
use std::sync::Arc;

/// What is on the disk for the mesh of each [`EditableMesh`](edit_mesh_types::EditableMesh), by
/// path.
#[derive(Resource, Debug, Default)]
#[resource(id = "modeling.files")]
pub struct MeshFiles(pub BTreeMap<String, MeshFile>);

#[derive(Clone, Debug)]
pub enum MeshFile {
    /// It is read in the background.
    Reading,
    /// The mesh as it was read the last time. What is in memory changed if it is
    /// another one.
    Known(Arc<EditMesh>),
    Failed(String),
}

impl MeshFiles {
    /// The meshes of the scene that are not on the disk as they are in memory, by path.
    ///
    /// # Arguments
    ///
    /// * `assets` - The meshes in memory.
    /// * `objects` - The objects of the scene that have a mesh.
    pub fn changed(
        &self,
        assets: &Assets,
        objects: &Query<&EditableMesh>,
    ) -> BTreeMap<String, Arc<EditMesh>> {
        let changed = objects.iter().filter_map(|object| {
            let mesh = &assets.get::<StoredMesh>(&object.path)?.0;
            let is_saved = self.is_saved(&object.path, mesh);
            (!is_saved).then(|| (object.path.clone(), mesh.clone()))
        });
        changed.collect()
    }

    /// The paths of all the meshes in memory that are not on the disk as they are, even those
    /// that no object uses anymore.
    ///
    /// # Arguments
    ///
    /// * `assets` - The meshes in memory.
    pub fn all_changed(&self, assets: &Assets) -> Vec<String> {
        let meshes = assets.all::<StoredMesh>();
        let changed = meshes.filter(|(path, mesh)| !self.is_saved(path, &mesh.0));
        changed.map(|(path, _)| path.to_owned()).collect()
    }

    /// Whether the mesh in memory is the one of the disk.
    ///
    /// # Arguments
    ///
    /// * `path` - The path of the file.
    /// * `mesh` - The mesh in memory.
    fn is_saved(&self, path: &str, mesh: &Arc<EditMesh>) -> bool {
        match self.0.get(path) {
            Some(MeshFile::Known(saved)) => Arc::ptr_eq(saved, mesh),
            _ => false,
        }
    }

    /// Tells that the mesh is now on the disk.
    ///
    /// # Arguments
    ///
    /// * `path` - The path of the file.
    /// * `mesh` - The mesh that was written.
    pub fn saved(&mut self, path: impl Into<String>, mesh: Arc<EditMesh>) {
        self.0.insert(path.into(), MeshFile::Known(mesh));
    }
}
