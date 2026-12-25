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
    /// A mesh that comes from a file.
    ///
    /// # Arguments
    ///
    /// * `path` - The path of the file.
    /// * `mesh` - The mesh.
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
        let new = mesh.clone();
        match mesh {
            Some(mesh) => assets.insert(path.as_str(), StoredMesh(mesh)),
            None => _ = assets.remove::<StoredMesh>(&path),
        }
        Ok(Box::new(Replaced {
            bytes: bytes_apart(old.as_deref(), new.as_deref()),
            back: Self { path, mesh: old },
        }))
    }
}

/// Puts back the mesh that [`ReplaceMesh`] replaced.
struct Replaced {
    back: ReplaceMesh,
    /// What only the old mesh keeps in memory.
    bytes: usize,
}

impl Command for Replaced {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        Box::new(self.back).apply(world)
    }

    fn bytes(&self) -> usize {
        self.bytes
    }
}

/// How much memory a mesh takes that another one does not share.
///
/// # Arguments
///
/// * `mesh` - the one to measure
/// * `other` - the one that stays anyway
fn bytes_apart(mesh: Option<&EditMesh>, other: Option<&EditMesh>) -> usize {
    let nothing = EditMesh::default();
    mesh.map_or(0, |mesh| mesh.bytes_apart(other.unwrap_or(&nothing)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Domain, Weight, Weights};
    use glam::Vec3;

    #[test]
    fn undo_counts_only_what_changed() {
        let positions = vec![Vec3::ZERO, Vec3::X, Vec3::Y];
        let mesh = EditMesh::new(positions, &[vec![0, 1, 2]], &[]).unwrap();
        let mut painted = mesh.clone();
        let vertices = vec![vec![Weight::default()]; 3];
        let weights = Weights::new(vec!["bone".to_owned()], vertices).unwrap();
        painted.set_weights(weights).unwrap();
        let mut world = World::new();
        world.insert_resource(Assets::default());
        let mut replace = |mesh: &EditMesh| {
            let replace = Box::new(ReplaceMesh::new("mesh", mesh.clone()));
            replace.apply(&mut world).unwrap().bytes()
        };
        assert_eq!(replace(&mesh), 0);
        assert_eq!(replace(&painted), 0);
        assert_eq!(
            replace(&mesh),
            3 * (size_of::<Vec<Weight>>() + size_of::<Weight>())
        );
        assert!(replace(&EditMesh::default()) > 3 * size_of::<Vec3>());
        let mut selected = mesh.clone();
        let selection = vec![true; 3];
        selected
            .set_values(Domain::Vertex, "selected", selection)
            .unwrap();
        replace(&selected);
        assert_eq!(replace(&mesh), 3);
    }
}
