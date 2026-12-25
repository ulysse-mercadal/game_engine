use crate::EditMesh;
use bevy_reflect::Reflect;
use engine_api::ecs::{Component, World};
use engine_api::{Assets, Command, CommandError};
use std::sync::Arc;

/// The mesh of this object can be edited. What is drawn is computed from it.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "edit_mesh.source", always_active)]
pub struct EditableMesh {
    /// Its file, from the folder of the assets. Objects with the same one share the mesh, which
    /// is the [`StoredMesh`] with this name.
    pub path: String,
}

/// An [`EditMesh`] in memory, as it is now in the editor. It may not be saved yet.
#[derive(Clone, Debug, Default)]
pub struct StoredMesh(pub Arc<EditMesh>);

engine_api::asset!(StoredMesh, "edit_mesh.mesh");

/// Replaces the mesh of every object that has this path, or adds it.
pub struct ReplaceMesh {
    pub path: String,
    /// `None` removes it.
    pub mesh: Option<Arc<EditMesh>>,
}

impl ReplaceMesh {
    pub fn new(path: impl Into<String>, mesh: EditMesh) -> Self {
        Self {
            path: path.into(),
            mesh: Some(Arc::new(mesh)),
        }
    }
}

impl Command for ReplaceMesh {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        let Self { path, mesh } = *self;
        let assets = world.resource_mut::<Assets>();
        let mut assets = assets.ok_or_else(|| CommandError::new("the world has no assets"))?;
        let old = assets.get::<StoredMesh>(&path).map(|old| old.0.clone());
        match mesh {
            Some(mesh) => assets.insert(path.as_str(), StoredMesh(mesh)),
            None => _ = assets.remove::<StoredMesh>(&path),
        }
        Ok(Box::new(Self { path, mesh: old }))
    }
}
