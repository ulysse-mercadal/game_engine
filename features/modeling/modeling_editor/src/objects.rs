//! Objects that get a mesh to edit.

use crate::operations::{Choice, LastOperation, apply, refuse, replace};
use crate::state::stored;
use edit_mesh_types::{EditMesh, EditableMesh, FILE_EXTENSION};
use editor_api::ui_kit::tr;
use editor_api::{Commands, WorldView};
use engine_api::ecs::{Entity, World};
use engine_api::{
    Assets, Batch, Command, CommandError, Duplicate, RemoveComponent, SetComponent, Spawn,
};
use scene_types::{Mesh, MeshInstance, Name, Transform};
use std::sync::Arc;

/// Where new meshes are saved, in the folder of the assets.
const FOLDER: &str = "meshes";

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
pub fn make_editable(world: WorldView, commands: &mut Commands, object: Entity) {
    if world.get::<EditableMesh>(object).is_some() {
        return;
    }
    let Some(instance) = drawn(world, object) else {
        return;
    };
    let Some(mut mesh) = world.resource::<Assets>().and_then(|assets| {
        let mesh = assets.get::<Mesh>(&instance.mesh)?;
        Some(EditMesh::from_triangles(mesh))
    }) else {
        return;
    };
    if !instance.material.is_empty() {
        mesh.set_materials(vec![instance.material]);
    }
    let name = world.get::<Name>(object).map(|name| name.0.clone());
    let path = free_path(world, &name.unwrap_or_default(), &[]);
    let changes: Vec<Box<dyn Command>> = vec![
        Box::new(replace(&path, Arc::new(mesh))),
        Box::new(RemoveComponent::new::<MeshInstance>(object)),
        Box::new(SetComponent::new(object, &EditableMesh { path })),
    ];
    commands.run(tr("Make the mesh editable"), Batch(changes));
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
    let path = free_path(world, tr(label), &[]);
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

/// A path that no mesh has, on the disk or in memory. `taken` has those that were just given.
fn free_path(world: WorldView, name: &str, taken: &[String]) -> String {
    let assets = world.resource::<Assets>();
    let is_free = |path: &str| {
        let on_disk = |assets: &Assets| assets.folder.join(path).exists();
        let is_taken = taken.iter().any(|it| it == path) || stored(world, path).is_some();
        !is_taken && !assets.as_ref().is_some_and(|it| on_disk(it))
    };
    first_free(name, is_free)
}

/// Names of files leave out what some disks refuse.
fn first_free(name: &str, is_free: impl Fn(&str) -> bool) -> String {
    let allowed = |it: char| it.is_alphanumeric() || matches!(it, ' ' | '-' | '_');
    let name: String = name.chars().filter(|it| allowed(*it)).collect();
    let name = match name.trim() {
        "" => "mesh",
        name => name,
    };
    let first = format!("{FOLDER}/{name}.{FILE_EXTENSION}");
    let others = (2..).map(|number| format!("{FOLDER}/{name} {number}.{FILE_EXTENSION}"));
    let mut paths = std::iter::once(first).chain(others);
    paths.find(|path| is_free(path)).unwrap_or_default()
}

/// Copies objects, and gives each copy its own mesh.
pub struct CopyObjects(pub Vec<Entity>);

impl Command for CopyObjects {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        let remove_copies = Box::new(Duplicate(self.0)).apply(world)?;
        let mut taken: Vec<String> = Vec::new();
        let mut changes: Vec<Box<dyn Command>> = Vec::new();
        for copy in remove_copies.targets() {
            let Some(old) = world.get::<EditableMesh>(copy).map(|it| it.path.clone()) else {
                continue;
            };
            let view = WorldView::new(world);
            let Some(mesh) = stored(view, &old) else {
                continue;
            };
            let name = world.get::<Name>(copy).map(|name| name.0.clone());
            let path = free_path(view, &name.unwrap_or_default(), &taken);
            taken.push(path.clone());
            changes.push(Box::new(replace(&path, mesh)));
            changes.push(Box::new(SetComponent::new(copy, &EditableMesh { path })));
        }
        match Box::new(Batch(changes)).apply(world) {
            Ok(remove_meshes) => Ok(Box::new(Batch(vec![remove_meshes, remove_copies]))),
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

    #[test]
    fn a_new_file_never_replaces_another_one() {
        let taken = ["meshes/Cube.mesh", "meshes/Cube 2.mesh"];
        let path = |name| first_free(name, |path| !taken.contains(&path));
        assert_eq!(path("Cube"), "meshes/Cube 3.mesh");
        assert_eq!(path("Tête/../a:b"), "meshes/Têteab.mesh");
        assert_eq!(path("?"), "meshes/mesh.mesh");
    }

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
}
