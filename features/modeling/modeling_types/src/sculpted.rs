use edit_mesh_types::EditMesh;
use engine_api::ecs::{Entity, Resource, World};
use engine_api::{Assets, Command, CommandError};
use glam::Vec3;
use scene_types::{Mesh, VertexMove};
use std::ops::DerefMut;
use std::sync::Arc;

/// The object that the user sculpts. It is drawn without its modifiers, and what is drawn is
/// [ready to move](EditMesh::parts_to_move).
#[derive(Resource, Clone, Debug, Default)]
#[resource(id = "modeling.mesh_in_sculpt")]
pub struct MeshInSculpt {
    /// It has an [`EditableMesh`](edit_mesh_types::EditableMesh).
    pub object: Option<Entity>,
    /// What [`MoveDrawn`] made of what is drawn, that does not have to be computed again.
    pub drawn: Option<Arc<EditMesh>>,
}

impl MeshInSculpt {
    /// The start of a sculpture, or its end.
    ///
    /// # Arguments
    ///
    /// * `object` - What the user sculpts, or `None`.
    pub fn new(object: Option<Entity>) -> Self {
        Self {
            object,
            drawn: None,
        }
    }
}

impl Command for MeshInSculpt {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        Ok(Box::new(std::mem::replace(&mut *current(world)?, *self)))
    }
}

/// Moves vertices of what is drawn for the object that the user sculpts, much faster than when its
/// mesh is replaced.
#[derive(Clone, Debug, Default)]
pub struct MoveDrawn {
    /// For each mesh of the renderer, by name, the vertices to move.
    pub meshes: Vec<(String, Vec<VertexMove>)>,
    /// The mesh that is drawn from now on. `None` during a stroke, which has not made it yet.
    pub result: Option<Arc<EditMesh>>,
}

impl Command for MoveDrawn {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        let result = std::mem::replace(&mut current(world)?.drawn, self.result);
        let assets = world.resource_mut::<Assets>();
        let mut assets = assets.ok_or_else(|| CommandError::new("the plugin is gone"))?;
        let meshes = self.meshes.into_iter().filter_map(|(name, moves)| {
            let before = assets.edit(&name, |mesh: &mut Mesh| replace(mesh, moves))?;
            Some((name, before))
        });
        let meshes = meshes.collect();
        Ok(Box::new(Self { meshes, result }))
    }
}

/// What is sculpted now.
///
/// # Arguments
///
/// * `world` - The one with the object.
fn current(world: &World) -> Result<impl DerefMut<Target = MeshInSculpt>, CommandError> {
    let current = world.resource_mut::<MeshInSculpt>();
    current.ok_or_else(|| CommandError::new("the plugin is gone"))
}

/// Moves vertices. Returns what moves them back.
///
/// # Arguments
///
/// * `mesh` - What the renderer has.
/// * `moves` - Its vertices, each with its new place. Those that it does not have are left out.
fn replace(mesh: &mut Mesh, mut moves: Vec<VertexMove>) -> Vec<VertexMove> {
    moves.retain(|(index, _)| (*index as usize) < mesh.vertices().len());
    let before = moves.iter().map(|(index, _)| {
        let vertex = mesh.vertices()[*index as usize];
        (*index, [vertex.position, vertex.normal].map(Vec3::from))
    });
    let before = before.collect();
    mesh.move_vertices(moves);
    before
}
