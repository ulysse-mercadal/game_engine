//! The objects that the user copied, to paste them later, even once they changed or are gone.

use crate::state::stored;
use bevy_reflect::Reflect;
use edit_mesh_types::{EditMesh, EditableMesh};
use editor_api::ui_kit::tr;
use editor_api::{Action, ActionContext, ActionError, ActionLook, EditorRegistrar, WorldView};
use engine_api::ecs::{ChildOf, Component, CopiedEntities, EcsError, Entity, Resource, World};
use engine_api::{Batch, Command, CommandError, DespawnAll};
use modeling_editor_types::Quiet;
use modeling_types::GiveMeshes;
use scene_editor_types::ancestors;
use scene_types::{GlobalTransform, Transform};
use std::sync::Arc;

/// Adds the actions that copy and paste objects.
///
/// # Arguments
///
/// * `registrar` - The one of the plugin.
pub fn register(registrar: &mut EditorRegistrar) {
    registrar.action(ActionLook::<KeepCopies>::new("Copy"));
    registrar.action(ActionLook::<PasteCopies>::new("Paste"));
}

/// Objects as they were when the user copied them. It is in the session.
#[derive(Resource, Clone)]
#[resource(id = "modeling_editor.copied")]
pub struct CopiedObjects {
    objects: Arc<CopiedEntities>,
    /// The place of each one in the world. `None` for one that has none.
    places: Vec<Option<Transform>>,
    /// The mesh of those that have one, or that something below them has.
    meshes: Vec<(Entity, Arc<EditMesh>)>,
}

impl CopiedObjects {
    /// Reads objects, with all that is below them.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `objects` - The objects.
    ///
    /// # Errors
    ///
    /// If one of them cannot be saved.
    pub fn of(world: WorldView, objects: &[Entity]) -> Result<Self, EcsError> {
        let is_below = |it: Entity| ancestors(world, it).any(|above| objects.contains(&above));
        let tops = objects.iter().copied().filter(|it| !is_below(*it));
        let tops: Vec<_> = tops.collect();
        let places = tops.iter().map(|it| {
            let place = world.get::<GlobalTransform>(*it)?;
            Transform::from_affine(&place.affine)
        });
        let places = places.collect();
        let copied = world.world().take_copy(&tops)?;
        let meshes = copied.all().filter_map(|it| {
            let path = world.get::<EditableMesh>(it)?.path.clone();
            Some((it, stored(world, &path)?))
        });
        Ok(Self {
            meshes: meshes.collect(),
            objects: Arc::new(copied),
            places,
        })
    }
}

/// Keeps objects as they are now, with everything below them, for `mesh.paste_objects` to make new ones like them. They
/// can change or be deleted in the meantime.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "mesh.copy_objects")]
pub struct KeepCopies {
    /// Those to copy, or the selected ones if there is none.
    pub objects: Vec<Entity>,
}

impl Action for KeepCopies {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        ctx.objects(&self.objects).map(drop)
    }

    /// The names go in the clipboard of the system too, since it only tells that the user pastes when it has a text.
    /// The view does that.
    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let objects = ctx.objects(&self.objects)?;
        let copied = CopiedObjects::of(ctx.world, &objects);
        let copied = copied.map_err(|error| ActionError::new(error.to_string()))?;
        ctx.session.insert(copied);
        Ok(())
    }
}

/// Makes new objects like those of `mesh.copy_objects`, at the same place. Each has its own mesh, and none has a parent.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "mesh.paste_objects")]
pub struct PasteCopies {}

impl Action for PasteCopies {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        ctx.check_stopped()?;
        match ctx.session.get::<CopiedObjects>() {
            Some(_) => Ok(()),
            None => Err(ActionError::new(tr("Nothing was copied"))),
        }
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        self.check(ctx)?;
        if let Some(copied) = ctx.session.get::<CopiedObjects>() {
            let paste = PasteObjects(copied.clone());
            ctx.commands.run(tr("Paste"), paste);
        }
        Ok(())
    }
}

/// Puts new objects in the scene, where the copied ones were in the world. Each has its own mesh, and none has a parent,
/// since the one of the first objects may be gone.
pub struct PasteObjects(pub CopiedObjects);

impl Command for PasteObjects {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        let CopiedObjects {
            objects,
            places,
            meshes,
        } = self.0;
        let copies = world.paste(&objects)?;
        let tops: Vec<_> = objects.asked().iter().map(|it| copies[it]).collect();
        let remove = |world: &mut World, tops: &[Entity]| {
            for top in tops {
                world.despawn(*top);
            }
        };
        for (top, place) in tops.iter().zip(places) {
            world.remove::<ChildOf>(*top);
            if let Some(place) = place
                && let Err(error) = world.insert(*top, place)
            {
                remove(world, &tops);
                return Err(error.into());
            }
        }
        let meshes = meshes.into_iter().map(|(it, mesh)| (copies[&it], mesh));
        match Box::new(GiveMeshes(meshes.collect())).apply(world) {
            Ok(remove_meshes) => {
                let undo = Batch(vec![remove_meshes, Box::new(DespawnAll(tops.clone()))]);
                Ok(Box::new(Quiet(Box::new(undo), tops)))
            }
            Err(error) => {
                remove(world, &tops);
                Err(error)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::operations::replace;
    use engine_api::Assets;
    use glam::Vec3;
    use scene_types::Name;

    #[test]
    fn a_pasted_object_is_as_when_it_was_copied() {
        let mut world = World::new();
        world.insert_resource(Assets::default());
        let path = "meshes/a.mesh".to_owned();
        let mesh = Arc::new(mesh_testing::cube());
        let first = Box::new(replace(&path, mesh.clone()));
        first.apply(&mut world).unwrap();
        let parent = world.spawn(()).unwrap();
        let place = Transform::at(Vec3::X);
        let object = world
            .spawn((
                EditableMesh { path: path.clone() },
                Name("a".to_owned()),
                ChildOf(parent),
                Transform::default(),
                GlobalTransform {
                    affine: place.affine(),
                },
            ))
            .unwrap();
        let copied = CopiedObjects::of(WorldView::new(&world), &[object]).unwrap();
        world.despawn(parent);
        let undo = Box::new(PasteObjects(copied)).apply(&mut world).unwrap();
        let pasted = undo.targets()[0];
        assert_eq!(world.get::<Name>(pasted).unwrap().0, "a");
        assert_eq!(*world.get::<Transform>(pasted).unwrap(), place);
        assert!(world.get::<ChildOf>(pasted).is_none());
        let new = world.get::<EditableMesh>(pasted).unwrap().path.clone();
        assert_ne!(new, path);
        let given = stored(WorldView::new(&world), &new).unwrap();
        assert!(Arc::ptr_eq(&given, &mesh));
        let redo = undo.apply(&mut world).unwrap();
        assert!(!world.is_alive(pasted));
        redo.apply(&mut world).unwrap();
        assert!(world.is_alive(pasted));
    }
}
