use crate::attach::known_bones;
use crate::place::real_transform;
use edit_mesh_types::{EditMesh, EditableMesh, ReplaceMesh, StoredMesh};
use engine_api::ecs::{ChildOf, Entity, World};
use engine_api::{
    Assets, Batch, Command, CommandError, Despawn, RemoveComponent, SetComponent, Spawn,
};
use glam::{Affine3A, Vec3};
use modeling_types::free_path;
use scene_types::{GlobalTransform, Name, Transform};
use skeleton_types::{Binding, Bone, SkeletonBone, Skin, find_around};
use std::collections::{BTreeMap, HashSet};
use std::ffi::OsStr;
use std::path::Path;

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

/// Removes a bone, but not those after it: they go on from the one before, which the meshes that
/// followed the bone now follow.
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
        let place = real_transform(world, self.0);
        let mut changes = self.give_weights(world);
        for child in world.sources::<ChildOf>(self.0) {
            let link: Box<dyn Command> = match parent {
                Some(parent) => Box::new(SetComponent::new(*child, &ChildOf(parent))),
                None => Box::new(RemoveComponent::new::<ChildOf>(*child)),
            };
            changes.push(link);
            let from_parent = place * real_transform(world, *child);
            if let Some(transform) = Transform::from_affine(&from_parent) {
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

impl RemoveBone {
    /// Makes the meshes that follow the bone follow the one before.
    ///
    /// # Arguments
    ///
    /// * `world` - Where the meshes are.
    fn give_weights(&self, world: &World) -> Vec<Box<dyn Command>> {
        let name = |bone| world.get::<Bone>(bone).map(|bone| bone.name.clone());
        let Some(gone) = name(self.0) else {
            return Vec::new();
        };
        let parent = world.get::<ChildOf>(self.0);
        let next = parent.and_then(|parent| name(parent.0));
        let mut changes: Vec<Box<dyn Command>> = Vec::new();
        let mut users: BTreeMap<String, Vec<Entity>> = BTreeMap::new();
        for (object, _) in world.query::<(Entity, &Skin)>().iter() {
            let mut bones = known_bones(world, object).unwrap_or_default();
            let found = find_around(world, object, [gone.as_str()].into_iter());
            let is_bent = bones.iter().any(|bone| bone.name == gone);
            if !is_bent || found != [Some(self.0)] {
                continue;
            }
            match world.get::<EditableMesh>(object) {
                Some(mesh) => {
                    bones.retain(|bone| bone.name != gone);
                    users.entry(mesh.path.clone()).or_default().push(object);
                }
                None => self.follow_next(world, &mut bones, &gone, next.as_deref()),
            }
            changes.push(Box::new(SetComponent::new(object, &Binding { bones })));
        }
        let mut taken = Vec::new();
        for (path, objects) in users {
            let merge = MergeWeights {
                path: &path,
                objects: &objects,
                gone: &gone,
                next: next.as_deref(),
            };
            changes.extend(merge.changes(world, &mut taken));
        }
        changes
    }

    /// Makes what followed the bone in the mesh of a file follow the one before. The mesh cannot
    /// change and knows its bones by their positions, so none of them leaves.
    ///
    /// # Arguments
    ///
    /// * `world` - Where the bones are.
    /// * `bones` - Those that the mesh is attached to.
    /// * `gone` - The name of the bone.
    /// * `next` - The name of the one before.
    fn follow_next(
        &self,
        world: &World,
        bones: &mut [SkeletonBone],
        gone: &str,
        next: Option<&str>,
    ) {
        let Some(next) = next else {
            return;
        };
        let known = bones.iter().find(|bone| bone.name == next).cloned();
        let from_next = real_transform(world, self.0);
        for bone in bones.iter_mut().filter(|bone| bone.name == gone) {
            *bone = known.clone().unwrap_or_else(|| SkeletonBone {
                name: next.to_owned(),
                from_mesh: from_next * bone.from_mesh,
            });
        }
    }
}

/// Merges the weights of a bone in the mesh of some objects.
struct MergeWeights<'a> {
    /// The file of the mesh.
    path: &'a str,
    /// Those that follow the bone.
    objects: &'a [Entity],
    /// The name of the bone.
    gone: &'a str,
    /// The name of the one that gets the weights.
    next: Option<&'a str>,
}

impl MergeWeights<'_> {
    /// Changes the mesh. If other objects draw it too, with their own bones, these get a copy.
    ///
    /// # Arguments
    ///
    /// * `world` - Where the objects are.
    /// * `taken` - The paths of the copies that were just made. The new one is added.
    fn changes(&self, world: &World, taken: &mut Vec<String>) -> Vec<Box<dyn Command>> {
        let Some(assets) = world.resource::<Assets>() else {
            return Vec::new();
        };
        let Some(mesh) = assets.get::<StoredMesh>(self.path) else {
            return Vec::new();
        };
        let mesh = merged(&mesh.0, self.gone, self.next);
        let all = world.query::<(Entity, &EditableMesh)>();
        let mut users = all.iter().filter(|(_, mesh)| mesh.path == self.path);
        if users.all(|(object, _)| self.objects.contains(&object)) {
            return vec![Box::new(ReplaceMesh::new(self.path, mesh))];
        }
        let name = Path::new(self.path).file_stem().and_then(OsStr::to_str);
        let path = free_path(Some(&assets), name.unwrap_or_default(), taken);
        taken.push(path.clone());
        let mut changes: Vec<Box<dyn Command>> = vec![Box::new(ReplaceMesh::new(&path, mesh))];
        changes.extend(self.objects.iter().map(|object| {
            let path = path.clone();
            Box::new(SetComponent::new(*object, &EditableMesh { path })) as Box<dyn Command>
        }));
        changes
    }
}

/// A mesh where the weights of a bone go to another one.
///
/// # Arguments
///
/// * `mesh` - The one to change.
/// * `gone` - The bone that has them.
/// * `next` - The one that gets them. They are lost without it.
fn merged(mesh: &EditMesh, gone: &str, next: Option<&str>) -> EditMesh {
    let weights = mesh.weights();
    let mut groups = weights.groups().to_vec();
    groups.retain(|group| group != gone);
    if let Some(next) = next.filter(|next| groups.iter().all(|group| group != next)) {
        groups.push(next.to_owned());
    }
    let weights = weights.moved_to(groups, |group| match group == gone {
        true => next.map(str::to_owned),
        false => Some(group.to_owned()),
    });
    let mut mesh = mesh.clone();
    let result = mesh.set_weights(weights);
    result.expect("there is still one list for each vertex");
    mesh
}

/// Creates an entity. Returns it with what removes it.
///
/// # Arguments
///
/// * `world` - Where to add it.
/// * `command` - Its components.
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
/// * `world` - Where to look.
/// * `entity` - The one to look for.
fn place(world: &World, entity: Entity) -> Affine3A {
    let place = world.get::<GlobalTransform>(entity);
    place.map(|place| place.affine).unwrap_or_default()
}

/// A name that no bone has.
///
/// # Arguments
///
/// * `world` - Where the bones are.
/// * `name` - The one to have if it is free.
fn free_name(world: &World, name: &str) -> String {
    let bones = world.query::<&Bone>();
    let taken: HashSet<_> = bones.iter().map(|bone| bone.name.clone()).collect();
    let others = (2..).map(|number| format!("{name} {number}"));
    let mut names = std::iter::once(name.to_owned()).chain(others);
    let free = names.find(|name| !taken.contains(name));
    free.unwrap_or_default()
}
