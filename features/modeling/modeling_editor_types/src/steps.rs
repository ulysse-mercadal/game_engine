use crate::{ModifierBinding, Quiet, with_settings};
use edit_mesh_types::{EditMesh, EditableMesh, ReplaceMesh, StoredMesh};
use engine_api::ecs::{ChildOf, Entity, Value, World};
use engine_api::{
    Assets, Batch, Command, CommandError, DespawnAll, Duplicate, RemoveComponent, SetComponent,
    Spawn,
};
use glam::Affine3A;
use modeling_types::{MakeEditable, OwnMeshes, StackedModifier, is_shared, modifiers_of};
use scene_types::{Name, Transform};
use std::sync::Arc;

/// The objects above another one, the closest first.
///
/// # Arguments
///
/// * `world` - Where they are.
/// * `object` - The object.
pub fn ancestors(world: &World, object: Entity) -> impl Iterator<Item = Entity> {
    let parent = |object: Entity| world.get::<ChildOf>(object).map(|parent| parent.0);
    std::iter::successors(parent(object), move |object| parent(*object))
}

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

/// A modifier to give to an object.
pub struct NewModifier {
    /// What the user reads.
    pub name: String,
    /// Id of its component.
    pub component: &'static str,
    /// Those that are missing have their usual value.
    pub settings: Value,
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

    /// Adds an object, and returns it.
    ///
    /// # Arguments
    ///
    /// * `object` - Its components.
    ///
    /// # Errors
    ///
    /// Fails if one of them cannot be added.
    pub fn add(&mut self, object: Spawn) -> Result<Entity, CommandError> {
        let added = self.run(object)?;
        let none = || CommandError::new("the object cannot be added");
        added.first().copied().ok_or_else(none)
    }

    /// Gives a modifier to an object, before the others or after them.
    ///
    /// # Arguments
    ///
    /// * `object` - The object.
    /// * `modifier` - The modifier.
    /// * `is_first` - Whether it comes before.
    ///
    /// # Errors
    ///
    /// Fails if the plugin of the modifier is gone, or if it refuses the settings.
    pub fn add_modifier(
        &mut self,
        object: Entity,
        modifier: NewModifier,
        is_first: bool,
    ) -> Result<Entity, CommandError> {
        let others = modifiers_of(self.world, object).into_iter();
        let orders = others.filter_map(|it| Some(self.world.get::<StackedModifier>(it)?.order));
        let order = match is_first {
            true => orders.min().map_or(0, |first| first - 1),
            false => orders.max().map_or(0, |last| last + 1),
        };
        let mut added = Spawn::default()
            .with(&Name(modifier.name))
            .with(&ChildOf(object))
            .with(&StackedModifier { order });
        added
            .0
            .push((modifier.component.to_owned(), modifier.settings));
        self.add(added)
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

    /// Puts an object below another one, without moving it in the world. A slanted place, which a
    /// position, a rotation and a scale cannot tell, becomes the closest one that is not.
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
    ) -> Result<(), CommandError> {
        if self.world.get::<Transform>(object).is_some() {
            let above = parent.map(|parent| self.place(parent)).unwrap_or_default();
            let transform = Transform::from_affine(&(above.inverse() * self.place(object)));
            let transform = transform.ok_or_else(|| CommandError::new("the object is flat"))?;
            self.run(SetComponent::new(object, &transform))?;
        }
        let is_inside = self.world.get::<ChildOf>(object).is_some();
        if let Some(parent) = parent {
            self.run(SetComponent::new(object, &ChildOf(parent)))?;
        } else if is_inside {
            self.run(RemoveComponent::new::<ChildOf>(object))?;
        }
        Ok(())
    }

    /// Changes what the modifiers of an object remember, when its vertices move and the object goes
    /// elsewhere for them to stay at the same place in the world.
    ///
    /// # Arguments
    ///
    /// * `object` - The object.
    /// * `by` - How the vertices move.
    /// * `bindings` - Those that the plugins bring.
    ///
    /// # Errors
    ///
    /// Fails if the settings of a modifier cannot be read.
    pub fn move_bound(
        &mut self,
        object: Entity,
        by: Affine3A,
        bindings: &[ModifierBinding],
    ) -> Result<(), CommandError> {
        for modifier in modifiers_of(self.world, object) {
            let components = self.world.component_ids(modifier);
            let mut known = bindings.iter();
            let binding = known.find(|binding| components.contains(&binding.component));
            let settings =
                binding.and_then(|it| Some((it, self.world.value(modifier, it.component)?)));
            let Some((binding, settings)) = settings else {
                continue;
            };
            let settings = settings.map_err(CommandError::new)?;
            let change = (binding.move_rest)(&settings, by);
            let change = change.map_err(|error| CommandError::new(error.to_string()))?;
            self.run(SetComponent {
                entity: modifier,
                component: binding.component.to_owned(),
                value: with_settings(settings, change),
            })?;
        }
        Ok(())
    }

    /// Where an object is in the world, with what the steps before changed.
    ///
    /// # Arguments
    ///
    /// * `object` - The object.
    pub fn place(&self, object: Entity) -> Affine3A {
        let line = std::iter::once(object).chain(ancestors(self.world, object));
        let places = line.map_while(|it| Some(self.world.get::<Transform>(it)?.affine()));
        places.fold(Affine3A::IDENTITY, |below, place| place * below)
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
