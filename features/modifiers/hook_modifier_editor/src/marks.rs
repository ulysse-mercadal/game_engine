use crate::bound::BoundHook;
use editor_api::WorldView;
use engine_api::ecs::{ChildOf, Entity, component_from};
use glam::Vec3;
use modeling_types::StackedModifier;
use scene_editor_types::{Mark, ViewMark};
use scene_types::{GlobalTransform, MeshInstance};
use std::collections::BTreeSet;

/// Half of the length of the lines of a hook, in meters.
const SIZE: f32 = 0.25;

/// Draws the objects that pull vertices and that have no mesh, for the user to find them.
pub struct HookMarks;

impl ViewMark for HookMarks {
    fn marks(&self, world: WorldView, _: &[Entity]) -> Vec<Mark> {
        let hooks = hooks(world).into_iter();
        let hooks = hooks.filter(|hook| world.get::<MeshInstance>(*hook).is_none());
        let marks = hooks.filter_map(|entity| {
            let place = world.get::<GlobalTransform>(entity)?.affine;
            let ends = Vec3::AXES.map(|axis| [-axis, axis].map(|end| end * SIZE));
            let lines = ends.map(|ends| ends.map(|end| place.transform_point3(end)));
            Some(Mark {
                entity,
                color: None,
                lines: lines.to_vec(),
            })
        });
        marks.collect()
    }
}

/// The objects that pull vertices.
///
/// # Arguments
///
/// * `world` - The scene.
fn hooks(world: WorldView) -> BTreeSet<Entity> {
    let modifiers = world.query::<(Entity, &StackedModifier, &ChildOf)>();
    let hooks = modifiers.iter().filter_map(|(modifier, ..)| {
        let settings = world.value(modifier, crate::COMPONENT)?.ok()?;
        component_from::<BoundHook>(settings).ok()?.object
    });
    hooks.collect()
}
