//! Rotations that only have curves for some of their angles.

use animation_types::{ValueKind, read, simplest_angles, write};
use bevy_reflect::PartialReflect;
use engine_api::ecs::{Entity, Resource};
use std::collections::HashMap;

/// The angles that were written, for the next frame. A rotation can be written with several
/// ones, so reading it back would give others past a quarter turn.
#[derive(Resource, Clone, Debug, Default)]
#[resource(id = "animation.angles")]
pub struct Angles(HashMap<(Entity, String, String), Written>);

#[derive(Clone, Debug)]
struct Written {
    angles: [f32; 3],
    /// How they are read back, as long as nothing else turned the object.
    read: Vec<f32>,
}

impl Angles {
    /// Same as [`write()`], for a rotation whose angles are not all written: it remembers
    /// those of the last time, because several angles can make the same rotation.
    /// Returns whether that changed something.
    ///
    /// # Arguments
    ///
    /// * `place` - The entity, the component and the field.
    /// * `component` - The component that has the field.
    /// * `numbers` - The new numbers, with their channels.
    pub fn write(
        &mut self,
        place: (Entity, &str, &str),
        component: &mut dyn PartialReflect,
        numbers: &[(u32, f32)],
    ) -> bool {
        let (entity, id, path) = place;
        let current = read(component, path);
        let rotation = current.filter(|it| it.kind == ValueKind::Rotation && numbers.len() < 3);
        let Some(rotation) = rotation else {
            return write(component, path, numbers);
        };
        let key = (entity, id.to_owned(), path.to_owned());
        let known = self.0.get(&key).filter(|it| it.read == rotation.values);
        let driven = [0, 1, 2].map(|axis| numbers.iter().any(|(channel, _)| *channel == axis));
        let mut angles = match (known, <[f32; 3]>::try_from(rotation.values)) {
            (Some(known), _) => known.angles,
            (None, Ok(angles)) => simplest_angles(angles, driven),
            (None, Err(_)) => return false,
        };
        for (channel, number) in numbers {
            if let Some(angle) = angles.get_mut(*channel as usize) {
                *angle = *number;
            }
        }
        let is_changed = write(
            component,
            path,
            &[0, 1, 2].map(|it| (it, angles[it as usize])),
        );
        if let Some(rotation) = read(component, path) {
            let read = rotation.values;
            self.0.insert(key, Written { angles, read });
        }
        is_changed
    }
}
