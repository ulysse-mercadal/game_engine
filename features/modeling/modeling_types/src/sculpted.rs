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
    pub look: SculptLook,
    /// The last object, that the look is about.
    last: Option<Entity>,
}

/// What the renderer has for the object that the user sculpts.
#[derive(Clone, Debug, Default)]
pub enum SculptLook {
    /// Nobody knows, so it has to be computed.
    #[default]
    Unknown,
    /// A stroke moves it. Nothing else changes it meanwhile.
    Moving,
    /// It looks like this mesh, that does not have to be computed again.
    Mesh(Arc<EditMesh>),
}

/// Shows an object as the one that the user sculpts, or none. It is still shown for a moment once this is taken back,
/// as an editor does before each change.
#[derive(Clone, Copy, Debug)]
pub struct SculptObject(pub Option<Entity>);

impl Command for SculptObject {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        let mut current = current(world)?;
        if self.0.is_some() && self.0 != current.last {
            current.look = SculptLook::Unknown;
            current.last = self.0;
        }
        let before = std::mem::replace(&mut current.object, self.0);
        Ok(Box::new(Self(before)))
    }
}

/// Moves vertices of what is drawn for the object that the user sculpts, much faster than when its
/// mesh is replaced.
#[derive(Clone, Debug, Default)]
pub struct MoveDrawn {
    /// For each mesh of the renderer, by name, the vertices to move.
    pub meshes: Vec<(String, Vec<VertexMove>)>,
    /// What is drawn is this from now on. It is unknown if a vertex to move is not there.
    pub look: SculptLook,
}

impl Command for MoveDrawn {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        let mut current = current(world)?;
        let assets = world.resource_mut::<Assets>();
        let mut assets = assets.ok_or_else(|| CommandError::new("the plugin is gone"))?;
        let mut look = std::mem::replace(&mut current.look, self.look);
        let mut meshes = Vec::with_capacity(self.meshes.len());
        for (name, moves) in self.meshes {
            let before = assets.edit(&name, |mesh: &mut Mesh| replace(mesh, moves));
            match before.flatten() {
                Some(before) => meshes.push((name, before)),
                None => {
                    current.look = SculptLook::Unknown;
                    look = SculptLook::Unknown;
                }
            }
        }
        Ok(Box::new(Self { meshes, look }))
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

/// Moves vertices. Returns what moves them back, or `None` without doing anything if one of them does not exist.
///
/// # Arguments
///
/// * `mesh` - What the renderer has.
/// * `moves` - Its vertices, each with its new place.
fn replace(mesh: &mut Mesh, moves: Vec<VertexMove>) -> Option<Vec<VertexMove>> {
    let before = moves.iter().map(|(index, _)| {
        let vertex = mesh.vertices().get(*index as usize)?;
        Some((*index, [vertex.position, vertex.normal].map(Vec3::from)))
    });
    let before = before.collect::<Option<_>>()?;
    mesh.move_vertices(moves);
    Some(before)
}
