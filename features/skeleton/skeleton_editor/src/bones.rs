//! Draws bones as long as something of their model is selected.

use editor_api::WorldView;
use engine_api::Assets;
use engine_api::ecs::Entity;
use glam::Vec3;
use scene_editor_types::{Mark, ViewMark};
use scene_types::GlobalTransform;
use skeleton_editor_types::SceneLinks;
use skeleton_types::{
    Binding, Skeleton, SkeletonBone, Skin, bone_ends, find_around, whole_skeleton,
};
use std::collections::BTreeSet;

pub struct BoneMarks;

impl ViewMark for BoneMarks {
    fn marks(&self, world: WorldView, selected: &[Entity]) -> Vec<Mark> {
        let bones = selected.iter().flat_map(|entity| bones_of(world, *entity));
        let bones: BTreeSet<_> = bones.collect();
        let marks = bones.iter().map(|entity| Mark {
            entity: *entity,
            color: None,
            lines: lines(world, *entity),
        });
        marks.collect()
    }
}

/// The bones of the model that an object belongs to.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `entity` - The object.
fn bones_of(world: WorldView, entity: Entity) -> Vec<Entity> {
    let links = SceneLinks(world);
    let mut bones = whole_skeleton(&links, entity);
    let names = bone_names(world, entity);
    let names = names.iter().map(String::as_str);
    bones.extend(find_around(&links, entity, names).into_iter().flatten());
    bones
}

/// The bones that bend an object.
///
/// # Arguments
///
/// * `world` - Where to look.
/// * `entity` - The object.
fn bone_names(world: WorldView, entity: Entity) -> Vec<String> {
    let names = |bones: &[SkeletonBone]| bones.iter().map(|bone| bone.name.clone()).collect();
    if let Some(binding) = world.get::<Binding>(entity) {
        return names(&binding.bones);
    }
    let (skin, assets) = (world.get::<Skin>(entity), world.resource::<Assets>());
    let skeleton = skin.zip(assets).and_then(|(skin, assets)| {
        let skeleton = assets.get::<Skeleton>(&skin.skeleton)?;
        Some(names(&skeleton.bones))
    });
    skeleton.unwrap_or_default()
}

/// The lines that show a bone, one group for each of its ends.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `entity` - The bone.
fn lines(world: WorldView, entity: Entity) -> Vec<[Vec3; 2]> {
    let links = SceneLinks(world);
    let place = |entity| world.get::<GlobalTransform>(entity).map(|it| it.position());
    let Some(start) = place(entity) else {
        return Vec::new();
    };
    let ends = bone_ends(&links, place, entity);
    ends.into_iter()
        .flat_map(|end| spindle(start, end))
        .collect()
}

/// The lines from the start of a bone to one of its ends. They are wide near the start
/// and sharp at the end, so that the direction is clear.
///
/// # Arguments
///
/// * `start` - The start.
/// * `end` - The end.
fn spindle(start: Vec3, end: Vec3) -> Vec<[Vec3; 2]> {
    /// Where it is the widest, and how wide, compared to its length.
    const WIDEST: f32 = 0.1;
    let along = end - start;
    let Some(direction) = along.try_normalize() else {
        return Vec::new();
    };
    let side = direction.any_orthonormal_vector() * along.length() * WIDEST;
    let other = direction.cross(side);
    let ring = [side, other, -side, -other].map(|it| start + along * WIDEST + it);
    let lines = (0..4).flat_map(|i| {
        let corner = ring[i];
        [[start, corner], [corner, ring[(i + 1) % 4]], [corner, end]]
    });
    lines.collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_api::ecs::{ChildOf, World};
    use glam::Affine3A;
    use skeleton_types::Bone;

    /// Selecting one bone shows both.
    #[test]
    fn a_bone_goes_to_the_next_one() {
        let mut world = World::new();
        let bone = |x: f32| {
            let affine = Affine3A::from_translation(Vec3::X * x);
            let name = format!("{x}");
            (Bone { name }, GlobalTransform { affine })
        };
        let hip = world.spawn(bone(0.0)).unwrap();
        let leg = world.spawn(bone(2.0)).unwrap();
        world.insert(leg, ChildOf(hip)).unwrap();
        let marks = BoneMarks.marks(WorldView::new(&world), &[leg]);
        assert_eq!(marks.len(), 2);
        let end = |entity| {
            let mark = marks.iter().find(|mark| mark.entity == entity).unwrap();
            let points = mark.lines.iter().flatten();
            points.map(|point| point.x).fold(f32::MIN, f32::max)
        };
        assert!((end(hip) - 2.0).abs() < 1e-5 && (end(leg) - 3.0).abs() < 1e-5);
        assert!(BoneMarks.marks(WorldView::new(&world), &[]).is_empty());
    }
}
