//! Objects that get a mesh to edit.

use edit_mesh_types::EditableMesh;
use editor_api::WorldView;
use engine_api::ecs::{Entity, World};
use engine_api::{Assets, Batch, Command, CommandError, Duplicate};
use modeling_types::OwnMeshes;
use scene_types::{Mesh, MeshInstance};
use std::collections::HashSet;

/// Whether the user can change the mesh of an object, maybe once it is
/// [made editable](modeling_editor_types::MakeMeshEditable).
///
/// # Arguments
///
/// * `world` - The scene.
/// * `object` - The object.
pub fn can_edit(world: WorldView, object: Entity) -> bool {
    world.get::<EditableMesh>(object).is_some() || drawn(world, object).is_some()
}

/// What an object draws, if it is a mesh that is known.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `object` - The object.
fn drawn(world: WorldView, object: Entity) -> Option<MeshInstance> {
    let instance = world.get::<MeshInstance>(object)?.clone();
    let assets = world.resource::<Assets>()?;
    assets.get::<Mesh>(&instance.mesh).map(|_| instance)
}

/// Whether another object draws the same mesh, and changes with it.
///
/// # Arguments
///
/// * `world` - Where the objects are.
/// * `object` - The one to look at.
pub fn is_shared(world: WorldView, object: Entity) -> bool {
    let mesh = world.get::<EditableMesh>(object);
    mesh.is_some_and(|mesh| modeling_types::is_shared(&world.query(), &mesh.path))
}

/// Keeps objects selected, instead of everything that changes with them.
pub struct Quiet(pub Box<dyn Command>, pub Vec<Entity>);

impl Command for Quiet {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        let Self(command, objects) = *self;
        Ok(Box::new(Self(command.apply(world)?, objects)))
    }

    fn targets(&self) -> Vec<Entity> {
        self.1.clone()
    }
}

/// Copies objects with what is below them, and gives each copy its own mesh.
pub struct CopyObjects(pub Vec<Entity>);

impl Command for CopyObjects {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        let remove_copies = Box::new(Duplicate(self.0)).apply(world)?;
        let copies = remove_copies.targets();
        let below = copies.iter().flat_map(|copy| world.dependents(*copy));
        let mut seen = HashSet::new();
        let all = copies.iter().copied().chain(below);
        let all = all.filter(|entity| seen.insert(*entity)).collect();
        match Box::new(OwnMeshes(all)).apply(world) {
            Ok(remove_meshes) => {
                let remove = Batch(vec![remove_meshes, remove_copies]);
                Ok(Box::new(Quiet(Box::new(remove), copies)))
            }
            Err(error) => {
                remove_copies.apply(world)?;
                Err(error)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::operations::replace;
    use crate::state::stored;
    use engine_api::ecs::ChildOf;
    use scene_types::Name;
    use std::sync::Arc;

    #[test]
    fn a_copy_has_its_own_mesh() {
        let mut world = World::new();
        world.insert_resource(Assets::default());
        let path = "meshes/a.mesh".to_owned();
        let mesh = Arc::new(mesh_testing::cube());
        Box::new(replace(&path, mesh.clone()))
            .apply(&mut world)
            .unwrap();
        let object = (EditableMesh { path: path.clone() }, Name("a".to_owned()));
        let object = world.spawn(object).unwrap();
        let undo = Box::new(CopyObjects(vec![object])).apply(&mut world);
        let undo = undo.unwrap();
        let copy = undo.targets().into_iter().find(|it| *it != object).unwrap();
        let new = world.get::<EditableMesh>(copy).unwrap().path.clone();
        assert_ne!(new, path);
        assert!(Arc::ptr_eq(
            &stored(WorldView::new(&world), &new).unwrap(),
            &mesh
        ));
        let redo = undo.apply(&mut world).unwrap();
        assert!(!world.is_alive(copy));
        assert!(stored(WorldView::new(&world), &new).is_none());
        redo.apply(&mut world).unwrap();
        assert_eq!(world.get::<EditableMesh>(copy).unwrap().path, new);
    }

    #[test]
    fn what_is_below_a_copy_has_its_own_mesh_too() {
        let mut world = World::new();
        world.insert_resource(Assets::default());
        let path = "meshes/a.mesh".to_owned();
        let mesh = replace(&path, Arc::new(mesh_testing::cube()));
        Box::new(mesh).apply(&mut world).unwrap();
        let parent = world.spawn(Name("group".to_owned())).unwrap();
        let child = (EditableMesh { path: path.clone() }, ChildOf(parent));
        let child = world.spawn(child).unwrap();
        let undo = Box::new(CopyObjects(vec![parent])).apply(&mut world);
        let copies = undo.unwrap().targets();
        assert_eq!(copies.len(), 1);
        let copy = world.dependents(copies[0])[0];
        assert_ne!(world.get::<EditableMesh>(copy).unwrap().path, path);
        assert!(!is_shared(WorldView::new(&world), child));

        let twin = world.spawn(EditableMesh { path }).unwrap();
        assert!(is_shared(WorldView::new(&world), child));
        Box::new(OwnMeshes(vec![twin])).apply(&mut world).unwrap();
        assert!(!is_shared(WorldView::new(&world), child));
    }
}
