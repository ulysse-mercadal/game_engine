use edit_mesh_types::{EditMesh, EditableMesh, StoredMesh};
use engine_api::Assets;
use engine_api::ecs::{Resource, World};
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
    pub fn changed(&self, world: &World) -> BTreeMap<String, Arc<EditMesh>> {
        let Some(assets) = world.resource::<Assets>() else {
            return BTreeMap::new();
        };
        let objects = world.query::<&EditableMesh>();
        let changed = objects.iter().filter_map(|object| {
            let mesh = &assets.get::<StoredMesh>(&object.path)?.0;
            let is_saved = match self.0.get(&object.path) {
                Some(MeshFile::Known(saved)) => Arc::ptr_eq(saved, mesh),
                _ => false,
            };
            (!is_saved).then(|| (object.path.clone(), mesh.clone()))
        });
        changed.collect()
    }

    /// The mesh is now on the disk.
    pub fn saved(&mut self, path: impl Into<String>, mesh: Arc<EditMesh>) {
        self.0.insert(path.into(), MeshFile::Known(mesh));
    }
}
