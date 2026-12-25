use crate::{BoneShape, automatic_weights};
use edit_mesh_types::{EditMesh, EditableMesh, ReplaceMesh, StoredMesh};
use engine_api::ecs::{ChildOf, Entity, World};
use engine_api::{Assets, Batch, Command, CommandError, RemoveComponent, SetComponent};
use glam::Affine3A;
use modeling_types::MakeEditable;
use scene_types::{GlobalTransform, Transform};
use skeleton_types::{
    Binding, Bone, Skeleton, SkeletonBone, Skin, bone_ends, find_around, whole_skeleton,
};
use std::collections::HashSet;
use std::sync::Arc;

/// Attaches the mesh of an object to a skeleton, as both are now. Each vertex gets weights for
/// the bones around it. The object goes near the bones in the tree if it was apart, so that they
/// are found, and stays at the same place.
pub struct AttachToBones {
    pub object: Entity,
    /// Any bone of the skeleton.
    pub bone: Entity,
}

/// Takes the place of the bones of an object now as the one where its mesh is not bent. The
/// weights stay.
pub struct KeepPose(pub Entity);

/// Lets the mesh of an object be as it was made. Its weights stay for the next time.
pub struct DetachFromBones(pub Entity);

impl Command for AttachToBones {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        let before = Box::new(MakeEditable(self.object)).apply(world)?;
        let changes = self.changes(world);
        match changes.and_then(|changes| Box::new(Batch(changes)).apply(world)) {
            Ok(done) => Ok(Box::new(Batch(vec![done, before]))),
            Err(error) => {
                before.apply(world)?;
                Err(error)
            }
        }
    }

    fn targets(&self) -> Vec<Entity> {
        vec![self.object]
    }
}

impl AttachToBones {
    /// Everything to change once the mesh can be edited.
    ///
    /// # Arguments
    ///
    /// * `world` - where the object is
    fn changes(&self, world: &World) -> Result<Vec<Box<dyn Command>>, CommandError> {
        let bones = whole_skeleton(world, self.bone);
        let top = *bones
            .first()
            .ok_or_else(|| CommandError::new("there is no bone"))?;
        let place = place(world, self.object)?;
        let shapes = shapes(world, &bones)?;
        let (path, mesh) = stored(world, self.object)?;
        let positions = mesh.positions().iter();
        let positions: Vec<_> = positions.map(|it| place.transform_point3(*it)).collect();
        let refused = |error: edit_mesh_types::EditMeshError| CommandError::new(error.to_string());
        let weights = automatic_weights(&mesh, &positions, &shapes).map_err(refused)?;
        let mut mesh = EditMesh::clone(&mesh);
        mesh.set_weights(weights).map_err(refused)?;
        let mut changes: Vec<Box<dyn Command>> = vec![
            Box::new(ReplaceMesh::new(path, mesh)),
            Box::new(SetComponent::new(self.object, &Skin::default())),
            Box::new(SetComponent::new(
                self.object,
                &binding(world, &place, &bones)?,
            )),
        ];
        changes.extend(self.go_near(world, top, &place)?);
        Ok(changes)
    }

    /// Puts the object below what holds the bones, unless it already is.
    ///
    /// # Arguments
    ///
    /// * `world` - where both are
    /// * `top` - the highest bone
    /// * `place` - of the object
    fn go_near(
        &self,
        world: &World,
        top: Entity,
        place: &Affine3A,
    ) -> Result<Vec<Box<dyn Command>>, CommandError> {
        let name = world.get::<Bone>(top).map(|bone| bone.name.clone());
        let name = name.unwrap_or_default();
        let found = find_around(world, self.object, [name.as_str()].into_iter());
        if found == [Some(top)] {
            return Ok(Vec::new());
        }
        let parent = world.get::<ChildOf>(top).map_or(top, |link| link.0);
        let holder = world.get::<GlobalTransform>(parent).map(|it| it.affine);
        let transform = Transform::from_affine(&(holder.unwrap_or_default().inverse() * *place));
        let transform = transform.ok_or_else(|| CommandError::new("the skeleton is flat"))?;
        Ok(vec![
            Box::new(SetComponent::new(self.object, &ChildOf(parent))),
            Box::new(SetComponent::new(self.object, &transform)),
        ])
    }
}

impl Command for KeepPose {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        let place = place(world, self.0)?;
        let old = known_bones(world, self.0).ok_or_else(|| not_attached())?;
        let names = old.iter().map(|bone| bone.name.as_str());
        let found = find_around(world, self.0, names);
        let bones = old.iter().zip(found).map(|(old, bone)| {
            let bone = bone.and_then(|bone| world.get::<GlobalTransform>(bone));
            let from_mesh = bone.map(|bone| bone.affine.inverse() * place);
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
        Box::new(Batch(changes)).apply(world)
    }

    fn targets(&self) -> Vec<Entity> {
        vec![self.0]
    }
}

fn not_attached() -> CommandError {
    CommandError::new("the object is not attached to bones")
}

/// The bones that an object is attached to, as they were then.
///
/// # Arguments
///
/// * `world` - where the object is
/// * `object` - what has the mesh
fn known_bones(world: &World, object: Entity) -> Option<Vec<SkeletonBone>> {
    let skin = world.get::<Skin>(object)?;
    if let Some(binding) = world.get::<Binding>(object) {
        return Some(binding.bones.clone());
    }
    let assets = world.resource::<Assets>()?;
    Some(assets.get::<Skeleton>(&skin.skeleton)?.bones.clone())
}

/// Where an entity is in the world.
///
/// # Arguments
///
/// * `world` - where to look
/// * `entity` - the one to look for
fn place(world: &World, entity: Entity) -> Result<Affine3A, CommandError> {
    let place = world.get::<GlobalTransform>(entity).map(|it| it.affine);
    let place = place.filter(|it| it.inverse().is_finite());
    place.ok_or_else(|| CommandError::new("the object is flat, or has no place"))
}

/// The mesh of an object, with its path.
///
/// # Arguments
///
/// * `world` - where to look
/// * `object` - what has the mesh
fn stored(world: &World, object: Entity) -> Result<(String, Arc<EditMesh>), CommandError> {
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
/// * `world` - where to look
/// * `bones` - those to look for
///
/// # Errors
///
/// If two have the same name, since nothing could tell which one a vertex follows.
fn shapes(world: &World, bones: &[Entity]) -> Result<Vec<BoneShape>, CommandError> {
    let position = |entity| Some(world.get::<GlobalTransform>(entity)?.position());
    let mut names = HashSet::new();
    let shapes = bones.iter().map(|bone| {
        let name = world.get::<Bone>(*bone).map(|bone| bone.name.clone());
        let name = name.unwrap_or_default();
        if !names.insert(name.clone()) {
            let error = format!("several bones have the same name: {name}");
            return Err(CommandError::new(error));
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
/// * `world` - where the bones are
/// * `mesh` - where the mesh is
/// * `bones` - those to remember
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
