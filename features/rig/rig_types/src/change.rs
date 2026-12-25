use engine_api::ecs::{ChildOf, Entity, World};
use engine_api::{Batch, Command, CommandError, Despawn, SetComponent, Spawn};
use glam::{Affine3A, Vec3};
use scene_types::{GlobalTransform, Name, Transform};
use skeleton_types::Bone;
use std::collections::HashSet;

/// Adds a bone, at the end of another one or of a new skeleton. Its name is not the one of any
/// other bone.
pub struct AddBone {
    /// The bone that it goes on from. `None` for the first one of a skeleton.
    pub parent: Option<Entity>,
    /// Where it starts, in the world.
    pub place: Vec3,
    /// What the user calls it. A number follows if there is another one.
    pub name: String,
    /// The name of the object that holds a new skeleton.
    pub skeleton: String,
}

/// Removes a bone, but not those after it: they go on from the one before.
pub struct RemoveBone(pub Entity);

impl Command for AddBone {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        let name = free_name(world, &self.name);
        let bone = Bone { name: name.clone() };
        let mut undo: Vec<Box<dyn Command>> = Vec::new();
        let (parent, transform) = match self.parent {
            Some(parent) => {
                let holder = place(world, parent);
                let place = holder.inverse().transform_point3(self.place);
                if !place.is_finite() {
                    return Err(CommandError::new("the bone before is flat"));
                }
                (parent, Transform::at(place))
            }
            None => {
                let holder = Spawn::default()
                    .with(&Name(self.skeleton))
                    .with(&Transform::at(self.place));
                let (holder, remove) = spawn(world, holder)?;
                undo.push(remove);
                (holder, Transform::default())
            }
        };
        let bone = Spawn::default()
            .with(&Name(name))
            .with(&bone)
            .with(&transform)
            .with(&ChildOf(parent));
        match spawn(world, bone) {
            Ok((bone, remove)) => {
                undo.insert(0, remove);
                Ok(Box::new(Added(bone, Batch(undo))))
            }
            Err(error) => {
                Box::new(Batch(undo)).apply(world)?;
                Err(error)
            }
        }
    }
}

/// Removes a bone that was just added, and shows it until then.
struct Added(Entity, Batch);

impl Command for Added {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        let again = Box::new(self.1).apply(world)?;
        Ok(Box::new(AddAgain(self.0, again)))
    }

    fn targets(&self) -> Vec<Entity> {
        vec![self.0]
    }
}

/// The opposite of [`Added`].
struct AddAgain(Entity, Box<dyn Command>);

impl Command for AddAgain {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        let remove = self.1.apply(world)?;
        Ok(Box::new(Added(self.0, Batch(vec![remove]))))
    }
}

impl Command for RemoveBone {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        if !world.has::<Bone>(self.0) {
            return Err(CommandError::new("it is not a bone"));
        }
        let parent = world.get::<ChildOf>(self.0).map(|link| link.0);
        let holder = parent.map_or(Affine3A::IDENTITY, |parent| place(world, parent));
        let mut changes: Vec<Box<dyn Command>> = Vec::new();
        for child in world.sources::<ChildOf>(self.0) {
            let Some(parent) = parent else {
                return Err(CommandError::new("nothing holds what is below this bone"));
            };
            changes.push(Box::new(SetComponent::new(*child, &ChildOf(parent))));
            let from_holder = holder.inverse() * place(world, *child);
            if let Some(transform) = Transform::from_affine(&from_holder) {
                changes.push(Box::new(SetComponent::new(*child, &transform)));
            }
        }
        changes.push(Box::new(Despawn(self.0)));
        Box::new(Batch(changes)).apply(world)
    }

    fn targets(&self) -> Vec<Entity> {
        vec![self.0]
    }
}

/// Creates an entity. Returns it with what removes it.
///
/// # Arguments
///
/// * `world` - where to add it
/// * `command` - its components
fn spawn(world: &mut World, command: Spawn) -> Result<(Entity, Box<dyn Command>), CommandError> {
    let remove = Box::new(command).apply(world)?;
    let entity = remove.targets().first().copied();
    let entity = entity.ok_or_else(|| CommandError::new("nothing was added"))?;
    Ok((entity, remove))
}

/// Where an entity is in the world, or the origin if it has no place.
///
/// # Arguments
///
/// * `world` - where to look
/// * `entity` - the one to look for
fn place(world: &World, entity: Entity) -> Affine3A {
    let place = world.get::<GlobalTransform>(entity);
    place.map(|place| place.affine).unwrap_or_default()
}

/// A name that no bone has.
///
/// # Arguments
///
/// * `world` - where the bones are
/// * `name` - the one to have if it is free
fn free_name(world: &World, name: &str) -> String {
    let bones = world.query::<&Bone>();
    let taken: HashSet<_> = bones.iter().map(|bone| bone.name.clone()).collect();
    let others = (2..).map(|number| format!("{name} {number}"));
    let mut names = std::iter::once(name.to_owned()).chain(others);
    let free = names.find(|name| !taken.contains(name));
    free.unwrap_or_default()
}
