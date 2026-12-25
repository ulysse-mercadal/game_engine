//! Draws bones as long as something of their model is selected.

use crate::View;
use editor_api::WorldView;
use engine_api::Assets;
use engine_api::ecs::Entity;
use glam::Vec3;
use scene_editor_types::{Mark, ViewMark};
use scene_types::GlobalTransform;
use skeleton_types::{Binding, Links, Skeleton, SkeletonBone, Skin, all_below, find_around};
use std::collections::BTreeSet;

pub struct BoneMarks;

impl ViewMark for BoneMarks {
    fn marks(&self, world: WorldView, selected: &[Entity]) -> Vec<Mark> {
        let bones = selected.iter().flat_map(|entity| bones_of(world, *entity));
        let bones: BTreeSet<_> = bones.collect();
        let marks = bones.iter().map(|entity| Mark {
            entity: *entity,
            lines: lines(world, *entity),
        });
        marks.collect()
    }
}

/// The bones of the model that an object belongs to.
fn bones_of(world: WorldView, entity: Entity) -> Vec<Entity> {
    let links = View(world);
    let mut top = entity;
    let mut next = Some(entity).filter(|it| links.bone(*it).is_some());
    while let Some(bone) = next {
        top = bone;
        next = links.parent(bone).filter(|it| links.bone(*it).is_some());
    }
    let mut bones: Vec<_> = all_below(&links, top);
    let names = bone_names(world, entity);
    let names = names.iter().map(String::as_str);
    bones.extend(find_around(&links, entity, names).into_iter().flatten());
    bones
}

/// The bones that bend an object.
///
/// # Arguments
///
/// * `world` - where to look
/// * `entity` - the object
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

fn lines(world: WorldView, entity: Entity) -> Vec<[Vec3; 2]> {
    let links = View(world);
    let place = |entity| world.get::<GlobalTransform>(entity).map(|it| it.position());
    let Some(start) = place(entity) else {
        return Vec::new();
    };
    let is_bone = |entity: &&Entity| links.bone(**entity).is_some();
    let children = links.children(entity).iter().filter(is_bone);
    let mut ends: Vec<_> = children.filter_map(|child| place(*child)).collect();
    if ends.is_empty() {
        // The last one goes on in the same direction.
        let parent = links.parent(entity).filter(|it| is_bone(&it));
        let before = parent.and_then(place).map(|before| start - before);
        ends.push(start + before.map_or(Vec3::Y * 0.1, |it| it * 0.5));
    }
    ends.into_iter()
        .flat_map(|end| spindle(start, end))
        .collect()
}

/// Wide near the start and sharp at the end, so that its direction is clear.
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
        // Selecting one shows both.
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
