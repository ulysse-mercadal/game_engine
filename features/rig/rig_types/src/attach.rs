use crate::place::real_place;
use crate::{BoneShape, automatic_weights};
use edit_mesh_types::{Domain, EditMesh, EditableMesh, ReplaceMesh, StoredMesh, Weight, Weights};
use engine_api::ecs::{ChildOf, Entity, World};
use engine_api::{Assets, Batch, Command, CommandError, RemoveComponent, SetComponent};
use glam::{Affine3A, Vec3};
use modeling_types::{MakeEditable, OwnMeshes, is_shared};
use scene_types::Transform;
use skeleton_types::{
    Binding, Bone, Skeleton, SkeletonBone, Skin, bone_ends, find_around, whole_skeleton,
};
use std::collections::HashSet;
use std::sync::Arc;

/// Attaches the mesh of an object to a skeleton, as both really are, whatever an animation shows
/// for now. The object gets its own mesh if others share it. Each vertex gets weights for
/// the bones around it, unless the object is not attached yet and its mesh already has weights for
/// all these bones, such as those that [`DetachFromBones`] leaves. The object goes near the bones in
/// the tree if it was apart, so that they are found, and stays at the same place.
pub struct AttachToBones {
    pub object: Entity,
    /// Any bone of the skeleton.
    pub bone: Entity,
}

/// Takes the place of the bones of an object now as the one where its mesh is not bent. The
/// weights stay.
pub struct KeepPose(pub Entity);

/// Lets the mesh of an object be as it was made. Its weights stay for the next time. The mesh of a
/// file gets an empty group for each bone that did not pull it, which tells them from the bones that
/// are added later.
pub struct DetachFromBones(pub Entity);

impl Command for AttachToBones {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        let mut undo = vec![Box::new(MakeEditable(self.object)).apply(world)?];
        let done = self.own_mesh(world).and_then(|own| {
            undo.insert(0, own);
            Box::new(Batch(self.changes(world)?)).apply(world)
        });
        match done {
            Ok(done) => {
                undo.insert(0, done);
                Ok(Box::new(Batch(undo)))
            }
            Err(error) => {
                Box::new(Batch(undo)).apply(world)?;
                Err(error)
            }
        }
    }

    fn targets(&self) -> Vec<Entity> {
        vec![self.object]
    }
}

impl AttachToBones {
    /// Gives the object a copy of its mesh if others have the same: their weights stay. Returns
    /// what undoes it.
    ///
    /// # Arguments
    ///
    /// * `world` - Where the object is.
    fn own_mesh(&self, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        let (path, _) = stored(world, self.object)?;
        let shared = is_shared(&world.query(), &path);
        let objects = shared.then_some(self.object).into_iter().collect();
        Box::new(OwnMeshes(objects)).apply(world)
    }

    /// Everything to change once the mesh can be edited.
    ///
    /// # Arguments
    ///
    /// * `world` - Where the object is.
    fn changes(&self, world: &World) -> Result<Vec<Box<dyn Command>>, CommandError> {
        let bones = whole_skeleton(world, self.bone);
        if bones.is_empty() || bones.contains(&self.object) {
            return Err(CommandError::new(
                "select a bone that is not the object itself",
            ));
        }
        let place = place(world, self.object)?;
        let shapes = shapes(world, &bones)?;
        let (path, mesh) = stored(world, self.object)?;
        let mut mesh = EditMesh::clone(&mesh);
        let refused = |error: edit_mesh_types::EditMeshError| CommandError::new(error.to_string());
        if world.has::<Skin>(self.object) || !has_weights(&mesh, &shapes) {
            let old = known_bones(world, self.object).unwrap_or_default();
            let old: HashSet<_> = old.into_iter().map(|bone| bone.name).collect();
            mesh.set_weights(without(mesh.weights(), &old))
                .map_err(refused)?;
            let weights = automatic_weights(&mesh, &place, &shapes).map_err(refused)?;
            mesh.set_weights(weights).map_err(refused)?;
        }
        let mut changes: Vec<Box<dyn Command>> = vec![
            Box::new(ReplaceMesh::new(path, mesh)),
            Box::new(SetComponent::new(self.object, &Skin::default())),
            Box::new(SetComponent::new(
                self.object,
                &binding(world, &place, &bones)?,
            )),
        ];
        changes.extend(self.go_near(world, &bones, &shapes)?);
        Ok(changes)
    }

    /// Puts the object below what holds the bones, unless it already is. A copy of both then has
    /// its own bones.
    ///
    /// # Arguments
    ///
    /// * `world` - Where both are.
    /// * `bones` - Those of the skeleton, the highest one first.
    /// * `shapes` - The same, with their names.
    fn go_near(
        &self,
        world: &World,
        bones: &[Entity],
        shapes: &[BoneShape],
    ) -> Result<Vec<Box<dyn Command>>, CommandError> {
        let top = bones[0];
        let holder = world.get::<ChildOf>(top).map_or(top, |link| link.0);
        let names = shapes.iter().map(|shape| shape.name.as_str());
        let is_found = |from| {
            let found = find_around(world, from, names.clone()).into_iter();
            found.eq(bones.iter().map(|bone| Some(*bone)))
        };
        let is_held = is_below(world, self.object, holder) || is_below(world, top, self.object);
        if is_held && is_found(self.object) {
            return Ok(Vec::new());
        }
        if is_below(world, holder, self.object) || !is_found(holder) {
            return Err(CommandError::new(
                "other bones with the same names are next to this skeleton",
            ));
        }
        let place = real_place(world, holder).inverse() * real_place(world, self.object);
        let transform = Transform::from_affine(&place);
        let transform = transform.ok_or_else(|| CommandError::new("the skeleton is flat"))?;
        Ok(vec![
            Box::new(SetComponent::new(self.object, &ChildOf(holder))),
            Box::new(SetComponent::new(self.object, &transform)),
        ])
    }
}

/// Whether a mesh has a group for each of these bones, and some of them pull it.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `bones` - The bones to look for.
fn has_weights(mesh: &EditMesh, bones: &[BoneShape]) -> bool {
    let weights = mesh.weights();
    if bones.iter().any(|bone| weights.group(&bone.name).is_none()) {
        return false;
    }
    let is_bone = |group: &String| bones.iter().any(|bone| bone.name == *group);
    let groups: Vec<_> = weights.groups().iter().map(is_bone).collect();
    let pulls = |weight: &Weight| weight.value > 0.0 && groups[weight.group as usize];
    let mut vertices = 0..mesh.count(Domain::Vertex) as u32;
    vertices.any(|vertex| weights.of(vertex).iter().any(pulls))
}

/// Whether an entity is somewhere below another one.
///
/// # Arguments
///
/// * `world` - Where both are.
/// * `entity` - The one that may be below.
/// * `top` - The other one.
fn is_below(world: &World, entity: Entity, top: Entity) -> bool {
    let parent = |entity: &Entity| world.get::<ChildOf>(*entity).map(|link| link.0);
    std::iter::successors(parent(&entity), parent).any(|it| it == top)
}

/// Weights without some of the groups.
///
/// # Arguments
///
/// * `weights` - All of them.
/// * `names` - The groups to leave out.
pub fn without(weights: &Weights, names: &HashSet<String>) -> Weights {
    let old = weights.groups().iter();
    let kept: Vec<_> = old.filter(|name| !names.contains(*name)).cloned().collect();
    weights.moved_to(kept, |name| Some(name.to_owned()))
}

impl Command for KeepPose {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        let place = place(world, self.0)?;
        let old = known_bones(world, self.0).ok_or_else(not_attached)?;
        let names = old.iter().map(|bone| bone.name.as_str());
        let found = find_around(world, self.0, names);
        let bones = old.iter().zip(found).map(|(old, bone)| {
            let from_mesh = bone.map(|bone| real_place(world, bone).inverse() * place);
            SkeletonBone {
                name: old.name.clone(),
                from_mesh: from_mesh
                    .filter(Affine3A::is_finite)
                    .unwrap_or(old.from_mesh),
            }
        });
        let binding = Binding {
            bones: bones.collect(),
        };
        Box::new(SetComponent::new(self.0, &binding)).apply(world)
    }

    fn targets(&self) -> Vec<Entity> {
        vec![self.0]
    }
}

impl Command for DetachFromBones {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        if !world.has::<Skin>(self.0) {
            return Err(not_attached());
        }
        let mut changes: Vec<Box<dyn Command>> =
            vec![Box::new(RemoveComponent::new::<Skin>(self.0))];
        if world.has::<Binding>(self.0) {
            changes.push(Box::new(RemoveComponent::new::<Binding>(self.0)));
        }
        changes.extend(with_unused_bones(world, self.0));
        Box::new(Batch(changes)).apply(world)
    }

    fn targets(&self) -> Vec<Entity> {
        vec![self.0]
    }
}

/// What gives the mesh of an object a group for each bone of its skeleton. `None` if it has them all,
/// if it cannot be edited, or if [`AttachToBones`] attached it: a bone without a group is then a new
/// one.
///
/// # Arguments
///
/// * `world` - Where the object is.
/// * `object` - What has the mesh, attached to bones.
fn with_unused_bones(world: &World, object: Entity) -> Option<Box<dyn Command>> {
    if world.get::<Skin>(object)?.skeleton.is_empty() {
        return None;
    }
    let (path, mesh) = stored(world, object).ok()?;
    let known = known_bones(world, object)?;
    let names = known.iter().map(|bone| bone.name.as_str());
    let bone = find_around(world, object, names)
        .into_iter()
        .flatten()
        .next()?;
    let old = mesh.weights();
    let mut groups = old.groups().to_vec();
    for bone in whole_skeleton(world, bone) {
        let name = world.get::<Bone>(bone)?.name.clone();
        if !groups.contains(&name) {
            groups.push(name);
        }
    }
    if groups.len() == old.groups().len() {
        return None;
    }
    let weights = old.moved_to(groups, |name| Some(name.to_owned()));
    let mut mesh = EditMesh::clone(&mesh);
    mesh.set_weights(weights).ok()?;
    Some(Box::new(ReplaceMesh::new(path, mesh)))
}

fn not_attached() -> CommandError {
    CommandError::new("the object is not attached to bones")
}

/// The bones that an object is attached to, as they were then.
///
/// # Arguments
///
/// * `world` - Where the object is.
/// * `object` - What has the mesh.
pub fn known_bones(world: &World, object: Entity) -> Option<Vec<SkeletonBone>> {
    let skin = world.get::<Skin>(object)?;
    if let Some(binding) = world.get::<Binding>(object) {
        return Some(binding.bones.clone());
    }
    let assets = world.resource::<Assets>()?;
    Some(assets.get::<Skeleton>(&skin.skeleton)?.bones.clone())
}

/// Where an entity really is in the world.
///
/// # Arguments
///
/// * `world` - Where to look.
/// * `entity` - The one to look for.
///
/// # Errors
///
/// If nothing can be placed in it.
fn place(world: &World, entity: Entity) -> Result<Affine3A, CommandError> {
    let place = Some(real_place(world, entity)).filter(|it| it.inverse().is_finite());
    place.ok_or_else(|| CommandError::new("the object is flat"))
}

/// The mesh of an object, with its path.
///
/// # Arguments
///
/// * `world` - Where to look.
/// * `object` - What has the mesh.
///
/// # Errors
///
/// If it has none, or if it is not read yet.
pub fn stored(world: &World, object: Entity) -> Result<(String, Arc<EditMesh>), CommandError> {
    let unknown = || CommandError::new("the mesh is not read yet");
    let path = world
        .get::<EditableMesh>(object)
        .map(|mesh| mesh.path.clone());
    let path = path.ok_or_else(unknown)?;
    let assets = world.resource::<Assets>().ok_or_else(unknown)?;
    let mesh = assets.get::<StoredMesh>(&path).map(|mesh| mesh.0.clone());
    Ok((path, mesh.ok_or_else(unknown)?))
}

/// Where bones are, for the weights.
///
/// # Arguments
///
/// * `world` - Where to look.
/// * `bones` - Those to look for.
///
/// # Errors
///
/// If two have the same name, since nothing could tell which one a vertex follows.
fn shapes(world: &World, bones: &[Entity]) -> Result<Vec<BoneShape>, CommandError> {
    let position = |entity| Some(Vec3::from(real_place(world, entity).translation));
    let mut names = HashSet::new();
    let shapes = bones.iter().map(|bone| {
        let name = world.get::<Bone>(*bone).map(|bone| bone.name.clone());
        let name = name.unwrap_or_default();
        if !names.insert(name.clone()) {
            return Err(CommandError::new("several bones have the same name"));
        }
        Ok(BoneShape {
            name,
            start: position(*bone).unwrap_or_default(),
            ends: bone_ends(world, position, *bone),
        })
    });
    shapes.collect()
}

/// Remembers where bones are around a mesh.
///
/// # Arguments
///
/// * `world` - Where the bones are.
/// * `mesh` - Where the mesh is.
/// * `bones` - Those to remember.
fn binding(world: &World, mesh: &Affine3A, bones: &[Entity]) -> Result<Binding, CommandError> {
    let bones = bones.iter().map(|bone| {
        let name = world.get::<Bone>(*bone).map(|bone| bone.name.clone());
        Ok(SkeletonBone {
            name: name.unwrap_or_default(),
            from_mesh: place(world, *bone)?.inverse() * *mesh,
        })
    });
    Ok(Binding {
        bones: bones.collect::<Result<_, CommandError>>()?,
    })
}
