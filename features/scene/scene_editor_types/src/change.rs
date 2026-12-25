use crate::{Snap, ancestors, parent_of};
use editor_api::WorldView;
use engine_api::ecs::Entity;
use engine_api::{Batch, SetComponent};
use glam::{Affine3A, Quat, Vec3};
use scene_types::{GlobalTransform, Transform};

/// What a tool does to objects, in the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ObjectChange {
    Move(Vec3),
    /// Around a point.
    Turn {
        center: Vec3,
        axis: Vec3,
        angle: f32,
    },
    /// Along the axes of each object, which stays where it is.
    Scale(Vec3),
}

/// An object as it was before the change.
#[derive(Clone, Copy, Debug)]
pub struct ObjectBefore {
    pub entity: Entity,
    pub transform: Transform,
    parent: Affine3A,
}

impl ObjectBefore {
    /// `None` if it has no place, or if its parent is flat.
    pub fn of(world: WorldView, entity: Entity) -> Option<Self> {
        let transform = *world.get::<Transform>(entity)?;
        let parent = parent_of(world, entity);
        let parent = parent.and_then(|parent| world.get::<GlobalTransform>(parent));
        let parent = parent.map(|place| place.affine).unwrap_or_default();
        parent.inverse().is_finite().then_some(Self {
            entity,
            transform,
            parent,
        })
    }

    /// Leaves out the objects that already follow another one.
    pub fn of_all(world: WorldView, entities: &[Entity]) -> Vec<Self> {
        let first = entities.iter().filter(|it| !follows(world, **it, entities));
        first.filter_map(|it| Self::of(world, *it)).collect()
    }

    pub fn after(&self, change: ObjectChange) -> Transform {
        let mut new = self.transform;
        let to_parent = self.parent.inverse();
        match change {
            ObjectChange::Move(moved) => new.translation += to_parent.transform_vector3(moved),
            ObjectChange::Scale(factors) => new.scale *= factors,
            ObjectChange::Turn {
                center,
                axis,
                angle,
            } => {
                let position = self.parent.transform_point3(new.translation);
                let turned = Quat::from_axis_angle(axis, angle) * (position - center);
                new.translation = to_parent.transform_point3(center + turned);
                // Seen from a mirror, things turn the other way.
                let mirror = self.parent.matrix3.determinant().signum();
                let axis = to_parent.transform_vector3(axis).normalize();
                let rotation = Quat::from_axis_angle(axis, angle * mirror);
                new.rotation = (rotation * new.rotation).normalize();
            }
        }
        new
    }
}

/// Gives objects their new places. `None` if nothing would change.
pub fn place_objects(
    world: WorldView,
    places: impl IntoIterator<Item = (Entity, Transform)>,
) -> Option<Batch> {
    let changed = places.into_iter().filter(|(entity, new)| {
        let current = world.get::<Transform>(*entity);
        new.affine().is_finite() && current.is_some_and(|current| *current != *new)
    });
    let changes = changed.map(|(entity, new)| SetComponent::new(entity, &new));
    let changes = Batch::of(changes);
    (!changes.0.is_empty()).then_some(changes)
}

/// Whether an object moves along with one of these, being below it. A parent without a place
/// moves nothing.
fn follows(world: WorldView, entity: Entity, others: &[Entity]) -> bool {
    let has_place = |parent: &Entity| world.get::<Transform>(*parent).is_some();
    let mut parents = ancestors(world, entity).take_while(has_place);
    parents.any(|parent| others.contains(&parent))
}

/// The closest multiple of a step.
pub fn round_to(value: f32, step: f32) -> f32 {
    match step > 0.0 {
        true => (value / step).round() * step,
        false => value,
    }
}

pub fn snap_move(moved: Vec3, steps: Option<Snap>) -> Vec3 {
    let step = steps.map_or(0.0, |steps| steps.distance);
    moved.map(|value| round_to(value, step))
}

pub fn snap_angle(angle: f32, steps: Option<Snap>) -> f32 {
    let step = steps.map_or(0.0, |steps| steps.angle.to_radians());
    round_to(angle, step)
}

/// A scale of 0 could not be changed anymore.
pub fn snap_scale(factors: Vec3, steps: Option<Snap>) -> Vec3 {
    const SMALLEST: f32 = 0.01;
    let step = steps.map_or(0.0, |steps| steps.scale);
    factors.map(|factor| round_to(factor, step).max(SMALLEST))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::FRAC_PI_2;

    fn below(parent: Affine3A, transform: Transform) -> ObjectBefore {
        let entity = engine_api::ecs::World::new().spawn(()).unwrap();
        ObjectBefore {
            entity,
            transform,
            parent,
        }
    }

    fn assert_same(a: Affine3A, b: Affine3A) {
        assert!(a.abs_diff_eq(b, 1e-4), "{a:?} is not {b:?}");
    }

    #[test]
    fn a_move_is_in_the_world_whatever_the_parent() {
        let parent = Affine3A::from_scale_rotation_translation(
            Vec3::splat(2.0),
            Quat::from_rotation_y(0.7),
            Vec3::X,
        );
        let before = below(parent, Transform::at(Vec3::ONE));
        let after = before.after(ObjectChange::Move(Vec3::Y));
        let expected = Affine3A::from_translation(Vec3::Y) * parent * before.transform.affine();
        assert_same(parent * after.affine(), expected);
    }

    #[test]
    fn a_turn_is_in_the_world_even_in_a_mirror() {
        for scale in [Vec3::splat(2.0), Vec3::new(-1.0, 1.0, 1.0)] {
            let rotation = Quat::from_rotation_x(0.4);
            let parent = Affine3A::from_scale_rotation_translation(scale, rotation, Vec3::X);
            let before = below(parent, Transform::at(Vec3::new(0.0, 1.0, 3.0)));
            let (center, angle) = (Vec3::Z, FRAC_PI_2);
            let after = before.after(ObjectChange::Turn {
                center,
                axis: Vec3::Y,
                angle,
            });
            let turn = Affine3A::from_translation(center)
                * Affine3A::from_rotation_y(angle)
                * Affine3A::from_translation(-center);
            let expected = turn * parent * before.transform.affine();
            assert_same(parent * after.affine(), expected);
        }
    }

    #[test]
    fn steps_are_followed_only_when_asked() {
        let steps = Some(Snap {
            distance: 0.25,
            angle: 15.0,
            scale: 0.1,
        });
        let moved = Vec3::new(0.3, -0.1, 0.0);
        assert_eq!(snap_move(moved, steps), Vec3::new(0.25, 0.0, 0.0));
        assert_eq!(snap_move(moved, None), moved);
        assert_eq!(snap_angle(0.3, steps), 15.0_f32.to_radians());
        assert_eq!(snap_scale(Vec3::NEG_ONE, None), Vec3::splat(0.01));
    }
}
