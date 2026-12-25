//! Changes that need to see what the ones before them did.

use edit_mesh_types::{EditMesh, EditableMesh, ReplaceMesh, StoredMesh};
use engine_api::ecs::{ChildOf, Entity, World};
use engine_api::{
    Assets, Batch, Command, CommandError, DespawnAll, Duplicate, RemoveComponent, SetComponent,
};
use glam::Affine3A;
use modeling_editor_types::Quiet;
use modeling_types::{MakeEditable, OwnMeshes, StackedModifier, is_shared};
use scene_types::{GlobalTransform, Transform};
use std::sync::Arc;

/// Runs commands one after the other. They are undone together.
pub struct Steps<'a> {
    pub world: &'a mut World,
    /// What undoes each command, the first one first.
    done: Vec<Box<dyn Command>>,
}

/// A change made of steps. If one fails, those before it are undone.
pub struct InSteps<F> {
    /// What the user has selected once it is done.
    pub objects: Vec<Entity>,
    pub change: F,
}

impl<F> Command for InSteps<F>
where
    F: FnOnce(&mut Steps) -> Result<(), CommandError> + Send + 'static,
{
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        let Self { objects, change } = *self;
        let mut steps = Steps {
            world,
            done: Vec::new(),
        };
        let result = change(&mut steps);
        let Steps { world, mut done } = steps;
        done.reverse();
        let undo = Box::new(Batch(done));
        match result {
            Ok(()) => Ok(Box::new(Quiet(undo, objects))),
            Err(error) => {
                undo.apply(world)?;
                Err(error)
            }
        }
    }

    fn targets(&self) -> Vec<Entity> {
        self.objects.clone()
    }
}

/// The mesh of an object, with the path where it is saved.
pub struct Stored {
    pub path: String,
    pub mesh: Arc<EditMesh>,
}

impl Steps<'_> {
    /// Makes a change, and returns what it was for: the new entities if it makes some.
    ///
    /// # Arguments
    ///
    /// * `command` - The change.
    ///
    /// # Errors
    ///
    /// Fails if the command does.
    pub fn run(&mut self, command: impl Command + 'static) -> Result<Vec<Entity>, CommandError> {
        let undo = Box::new(command).apply(self.world)?;
        let targets = undo.targets();
        self.done.push(undo);
        Ok(targets)
    }

    /// The mesh of an object, that can be changed from now on.
    ///
    /// # Arguments
    ///
    /// * `object` - What has it.
    ///
    /// # Errors
    ///
    /// Fails if it has none, or if its mesh is not read yet.
    pub fn mesh(&mut self, object: Entity) -> Result<Stored, CommandError> {
        self.run(MakeEditable(object))?;
        let path = self.world.get::<EditableMesh>(object);
        let path = path.map(|mesh| mesh.path.clone()).unwrap_or_default();
        let assets = self.world.resource::<Assets>();
        let mesh = assets.and_then(|assets| Some(assets.get::<StoredMesh>(&path)?.0.clone()));
        let mesh = mesh.ok_or_else(|| CommandError::new("the mesh is not read yet"))?;
        Ok(Stored { path, mesh })
    }

    /// The same, for a mesh that no other object has.
    ///
    /// # Arguments
    ///
    /// * `object` - What has it. It gets a copy if others use its mesh.
    ///
    /// # Errors
    ///
    /// Fails if it has none, or if its mesh is not read yet.
    pub fn own_mesh(&mut self, object: Entity) -> Result<Stored, CommandError> {
        let stored = self.mesh(object)?;
        if !is_shared(&self.world.query::<&EditableMesh>(), &stored.path) {
            return Ok(stored);
        }
        self.run(OwnMeshes(vec![object]))?;
        self.mesh(object)
    }

    /// Puts another mesh in the place of one.
    ///
    /// # Arguments
    ///
    /// * `path` - Where it is saved.
    /// * `mesh` - The new one.
    ///
    /// # Errors
    ///
    /// Fails if the mesh cannot be kept.
    pub fn replace(&mut self, path: &str, mesh: EditMesh) -> Result<(), CommandError> {
        self.run(ReplaceMesh::new(path, mesh)).map(drop)
    }

    /// What is directly below an object, apart from its modifiers.
    ///
    /// # Arguments
    ///
    /// * `object` - The object.
    pub fn children(&self, object: Entity) -> Vec<Entity> {
        let children = self.world.sources::<ChildOf>(object).iter().copied();
        let is_modifier = |child: &Entity| self.world.get::<StackedModifier>(*child).is_some();
        children.filter(|child| !is_modifier(child)).collect()
    }

    /// Copies an object with its modifiers, but without what is below it.
    ///
    /// # Arguments
    ///
    /// * `object` - The object.
    ///
    /// # Errors
    ///
    /// Fails if it cannot be copied.
    pub fn copy_alone(&mut self, object: Entity) -> Result<Entity, CommandError> {
        let copies = self.run(Duplicate(vec![object]))?;
        let no_copy = || CommandError::new("the object cannot be copied");
        let copy = *copies.first().ok_or_else(no_copy)?;
        self.run(DespawnAll(self.children(copy)))?;
        Ok(copy)
    }

    /// Puts an object below another one, without moving it in the world. Returns where it is then,
    /// which is not quite the same place if it was slanted.
    ///
    /// # Arguments
    ///
    /// * `object` - The object.
    /// * `parent` - The other one, or none for the root of the scene.
    ///
    /// # Errors
    ///
    /// Fails if the other one is flat: nothing below it could be at the same place.
    pub fn move_below(
        &mut self,
        object: Entity,
        parent: Option<Entity>,
    ) -> Result<Affine3A, CommandError> {
        let mut place = self.place(object);
        if self.world.get::<Transform>(object).is_some() {
            let above = parent.map(|parent| self.place(parent)).unwrap_or_default();
            let transform = Transform::from_affine(&(above.inverse() * place));
            let transform = transform.ok_or_else(|| CommandError::new("the object is flat"))?;
            self.run(SetComponent::new(object, &transform))?;
            place = above * transform.affine();
        }
        match parent {
            Some(parent) => self.run(SetComponent::new(object, &ChildOf(parent)))?,
            None => self.run(RemoveComponent::new::<ChildOf>(object))?,
        };
        Ok(place)
    }

    /// Where an object is in the world.
    ///
    /// # Arguments
    ///
    /// * `object` - The object.
    pub fn place(&self, object: Entity) -> Affine3A {
        let place = self.world.get::<GlobalTransform>(object);
        place.map(|place| place.affine).unwrap_or_default()
    }

    /// Changes the place of an object from its parent.
    ///
    /// # Arguments
    ///
    /// * `object` - The object. Nothing happens if it has no place.
    /// * `change` - Gives the new place from the one before.
    ///
    /// # Errors
    ///
    /// Fails if the new place is endless.
    pub fn change_place(
        &mut self,
        object: Entity,
        change: impl FnOnce(Affine3A) -> Affine3A,
    ) -> Result<(), CommandError> {
        let old = self.world.get::<Transform>(object).map(|place| *place);
        let Some(old) = old else {
            return Ok(());
        };
        let place = change(old.affine());
        let endless = || CommandError::new("the object would be too far");
        let new = Transform::from_affine(&place).ok_or_else(endless)?;
        self.run(SetComponent::new(object, &new)).map(drop)
    }
}
