//! Objects that get a mesh to edit.

use crate::operations::{Choice, LastOperation, apply, refuse, replace};
use crate::state::stored;
use edit_mesh_types::{EditMesh, EditableMesh};
use editor_api::ui_kit::tr;
use editor_api::{Commands, WorldView};
use engine_api::ecs::{Entity, World};
use engine_api::{Assets, Batch, Command, CommandError, Duplicate, SetComponent, Spawn};
use modeling_types::{MakeEditable, free_path};
use scene_types::{Mesh, MeshInstance, Name, Transform};
use std::collections::HashSet;
use std::sync::Arc;

/// Whether the user can change the mesh of an object, maybe once it is
/// [made editable](make_editable).
pub fn can_edit(world: WorldView, object: Entity) -> bool {
    world.get::<EditableMesh>(object).is_some() || drawn(world, object).is_some()
}

/// What an object draws, if it is a mesh that is known.
fn drawn(world: WorldView, object: Entity) -> Option<MeshInstance> {
    let instance = world.get::<MeshInstance>(object)?.clone();
    let assets = world.resource::<Assets>()?;
    assets.get::<Mesh>(&instance.mesh).map(|_| instance)
}

/// Gives an object its own mesh, that the user can change, instead of the one of a model.
/// Nothing if it has one.
///
/// # Arguments
///
/// * `world` - where the object is
/// * `commands` - what makes the change
/// * `object` - the one to change
pub fn make_editable(world: WorldView, commands: &mut Commands, object: Entity) {
    if world.get::<EditableMesh>(object).is_none() && can_edit(world, object) {
        commands.run(tr("Make the mesh editable"), MakeEditable(object));
    }
}

/// Adds an object with the shape that an operation makes from nothing.
pub fn add(world: WorldView, commands: &mut Commands, choice: &Choice) -> Option<LastOperation> {
    let label = choice.entry.label;
    let settings = choice.settings(world, None)?;
    let base = Arc::new(EditMesh::default());
    let result = match apply(world, choice.look.id(), &settings, &base) {
        Ok(result) => result,
        Err(error) => {
            refuse(commands, label, error);
            return None;
        }
    };
    let path = free_path(world.resource::<Assets>().as_deref(), tr(label), &[]);
    let object = Spawn::default()
        .with(&Name(tr(label).to_owned()))
        .with(&Transform::default())
        .with(&EditableMesh { path: path.clone() });
    let mesh = replace(&path, result.clone());
    commands.run(tr(label), Batch(vec![Box::new(mesh), Box::new(object)]));
    Some(LastOperation {
        look: choice.look.clone(),
        label,
        settings,
        base,
        result,
        path,
    })
}

/// Whether another object draws the same mesh, and changes with it.
pub fn is_shared(world: WorldView, object: Entity) -> bool {
    let Some(mesh) = world.get::<EditableMesh>(object) else {
        return false;
    };
    let users = world.query::<&EditableMesh>();
    users.iter().filter(|user| user.path == mesh.path).count() > 1
}

/// Gives objects a copy of their mesh, that nothing else changes. Those whose mesh is not read
/// stay as they are.
pub struct OwnMeshes(pub Vec<Entity>);

impl Command for OwnMeshes {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        let mut taken: Vec<String> = Vec::new();
        let mut changes: Vec<Box<dyn Command>> = Vec::new();
        let view = WorldView::new(world);
        for object in self.0 {
            let old = view.get::<EditableMesh>(object);
            let Some(mesh) = old.and_then(|old| stored(view, &old.path)) else {
                continue;
            };
            let name = view.get::<Name>(object).map(|name| name.0.clone());
            let path = free_path(
                view.resource::<Assets>().as_deref(),
                &name.unwrap_or_default(),
                &taken,
            );
            taken.push(path.clone());
            changes.push(Box::new(replace(&path, mesh)));
            changes.push(Box::new(SetComponent::new(object, &EditableMesh { path })));
        }
        Box::new(Batch(changes)).apply(world)
    }

    fn targets(&self) -> Vec<Entity> {
        self.0.clone()
    }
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
    use engine_api::ecs::ChildOf;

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
