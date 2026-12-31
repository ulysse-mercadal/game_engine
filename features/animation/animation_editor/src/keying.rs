//! Adds keys with the current values of the objects.

use crate::edit::Edit;
use crate::key_actions::check_property;
use animation_types::{
    Curves, Evaluator, Target, ValueKind, nearest_angles, read, simplest_angles,
};
use bevy_reflect::Reflect;
use editor_api::{ActionError, WorldView};
use engine_api::Extensions;
use engine_api::ecs::Entity;
use std::collections::BTreeSet;

/// A property to key.
#[derive(Reflect, Clone, Debug, PartialEq)]
pub struct Wanted {
    /// What is animated.
    pub object: Entity,
    /// The id of its component, such as `scene.transform`.
    pub component: String,
    /// A field of the component, such as `translation`. A dot goes inside a field.
    pub property: String,
    /// A single number of it, from 0 for X, or all of them.
    #[reflect(default)]
    pub channel: Option<u32>,
}

impl Wanted {
    /// Every channel of a property.
    ///
    /// # Arguments
    ///
    /// * `object` - The object.
    /// * `component` - The id of the component.
    /// * `property` - The path of the property in the component.
    pub fn whole(object: Entity, component: &str, property: &str) -> Self {
        Self {
            object,
            component: component.to_owned(),
            property: property.to_owned(),
            channel: None,
        }
    }

    /// A single curve.
    ///
    /// # Arguments
    ///
    /// * `entity` - The object that has it.
    /// * `target` - The curve.
    pub fn curve(entity: Entity, target: &Target) -> Self {
        Self {
            channel: Some(target.channel),
            ..Self::whole(entity, &target.component, &target.property)
        }
    }

    /// Refuses a property whose object is gone, or does not have it.
    ///
    /// # Arguments
    ///
    /// * `world` - Where the object is.
    ///
    /// # Errors
    ///
    /// Fails if the object is not there anymore, or without this property.
    pub fn check(&self, world: WorldView) -> Result<(), ActionError> {
        check_property(world, self.object, &self.target(self.channel.unwrap_or(0)))
    }

    /// The curve of a channel of the property.
    ///
    /// # Arguments
    ///
    /// * `channel` - The channel.
    pub fn target(&self, channel: u32) -> Target {
        Target {
            component: self.component.clone(),
            property: self.property.clone(),
            channel,
        }
    }
}

/// Adds keys with the current values. The new keys are the only selected ones. Locked
/// curves stay as they are.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `frame` - Where the keys go.
/// * `wanted` - The properties.
pub fn insert(world: WorldView, frame: f32, wanted: &[Wanted]) -> Edit {
    let mut edit = Edit::default();
    let extensions = world.resource::<Extensions>();
    let evaluator = extensions.as_deref().map(Evaluator::new);
    for wanted in wanted {
        let Some(values) = current(world, evaluator.as_ref(), wanted, frame) else {
            continue;
        };
        edit.load(world, wanted.object);
        let curves = edit.curves.entry(wanted.object).or_default();
        for (channel, value) in (0..).zip(values) {
            if wanted.channel.is_some_and(|wanted| wanted != channel) {
                continue;
            }
            let target = wanted.target(channel);
            let curve = curves.get_or_add(&target);
            if !curve.is_locked {
                let keys = BTreeSet::from([curve.insert(frame, value)]);
                edit.keys.set(wanted.object, &target, keys);
            }
        }
    }
    edit
}

/// The numbers of a property now. `None` if the object does not have it.
///
/// The curves of a rotation may have gone around several times: the angles are the
/// closest to theirs.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `evaluator` - What computes the curves.
/// * `wanted` - The property.
/// * `frame` - The current frame.
fn current(
    world: WorldView,
    evaluator: Option<&Evaluator>,
    wanted: &Wanted,
    frame: f32,
) -> Option<Vec<f32>> {
    let mut found = None;
    world.inspect(wanted.object, &wanted.component, |component| {
        found = read(component, &wanted.property);
    });
    let found = found?;
    let angles = <[f32; 3]>::try_from(found.values.as_slice());
    let (ValueKind::Rotation, Ok(angles)) = (found.kind, angles) else {
        return Some(found.values);
    };
    let curves = world.get::<Curves>(wanted.object);
    let shown = |channel: usize| {
        let curve = curves.as_deref()?.get(&wanted.target(channel as u32))?;
        evaluator?.value(curve, frame)
    };
    let known = [0, 1, 2].map(shown);
    let is_keyed = |channel: usize| wanted.channel == Some(channel as u32);
    let angles = match known.iter().any(Option::is_some) {
        true => nearest_angles(angles, known),
        false => simplest_angles(angles, [0, 1, 2].map(is_keyed)),
    };
    Some(angles.to_vec())
}
