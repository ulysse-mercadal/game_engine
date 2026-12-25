use engine_api::ecs::{Entity, Resource, Value};
use std::collections::HashMap;

/// The proportions of the scales that were changed as a whole. A scale that goes through
/// zero does not lose them.
#[derive(Resource, Default)]
#[resource(id = "inspector.proportions")]
pub struct Proportions {
    all: HashMap<Entity, Kept>,
}

struct Kept {
    /// The scale as it was left. If it is another one, it was changed in another way.
    written: Vec<Value>,
    proportions: Vec<f64>,
}

impl Proportions {
    /// Forgets the scales of the other entities.
    ///
    /// # Arguments
    ///
    /// * `entities` - Those to keep.
    pub fn keep_only(&mut self, entities: &[Entity]) {
        self.all.retain(|entity, _| entities.contains(entity));
    }

    /// Changes the other axes of a scale as much as the one that the user changed.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity that has the scale.
    /// * `old` - The scale before.
    /// * `scale` - The scale, where one axis has changed.
    /// * `axis` - The axis that changed.
    pub fn follow(&mut self, entity: Entity, old: &[Value], scale: &mut [Value], axis: usize) {
        let kept = self.all.remove(&entity);
        let kept = kept.filter(|kept| kept.written == old);
        let proportions = kept.map_or_else(|| numbers(old), |kept| kept.proportions);
        let proportions = scale_all(&proportions, axis, scale);
        let written = scale.to_vec();
        let kept = Kept {
            written,
            proportions,
        };
        self.all.insert(entity, kept);
    }
}

/// The values as numbers. What is not a number is 0.
///
/// # Arguments
///
/// * `values` - The values.
fn numbers(values: &[Value]) -> Vec<f64> {
    let numbers = values.iter().map(Value::as_f64);
    numbers.map(Option::unwrap_or_default).collect()
}

/// Changes the other axes of a scale as much as one of them. Returns the proportions to
/// keep. Those that start from a zero cannot be followed.
///
/// The new numbers are rounded to 32 bits, as the component holds them, to be known
/// again the next time.
///
/// # Arguments
///
/// * `proportions` - The proportions to follow.
/// * `axis` - The axis that changed.
/// * `scale` - The scale, where this axis has changed.
fn scale_all(proportions: &[f64], axis: usize, scale: &mut [Value]) -> Vec<f64> {
    let new = numbers(scale)[axis];
    let old = proportions[axis];
    let is_flat = proportions.iter().all(|part| *part == 0.0);
    if old == 0.0 && !is_flat {
        return numbers(scale);
    }
    for (index, part) in scale.iter_mut().enumerate() {
        let followed = match is_flat {
            true => new,
            false => proportions[index] * new / old,
        };
        if index != axis {
            *part = f64::from(followed as f32).into();
        }
    }
    match is_flat {
        true => numbers(scale),
        false => proportions.to_vec(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_api::ecs::World;

    #[test]
    fn a_scale_keeps_its_proportions_through_zero() {
        let entity = World::new().spawn(()).unwrap();
        let mut proportions = Proportions::default();
        let mut scale: Vec<Value> = vec![1.0.into(), 2.0.into(), (-4.0).into()];
        let mut set = |new: f64| {
            let old = scale.clone();
            scale[0] = new.into();
            proportions.follow(entity, &old, &mut scale, 0);
            numbers(&scale)
        };
        assert_eq!(set(2.0), [2.0, 4.0, -8.0]);
        assert_eq!(set(0.0), [0.0, 0.0, 0.0]);
        assert_eq!(set(0.5), [0.5, 1.0, -2.0]);
    }

    #[test]
    fn a_flat_scale_grows_in_the_axes_it_can() {
        let mut all_zero: Vec<Value> = vec![3.0.into(), 0.0.into(), 0.0.into()];
        scale_all(&[0.0; 3], 0, &mut all_zero);
        assert_eq!(numbers(&all_zero), [3.0; 3]);
        let mut flat: Vec<Value> = vec![3.0.into(), 2.0.into(), 2.0.into()];
        scale_all(&[0.0, 2.0, 2.0], 0, &mut flat);
        assert_eq!(numbers(&flat), [3.0, 2.0, 2.0]);
    }
}
