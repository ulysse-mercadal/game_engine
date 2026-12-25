//! Adds keys with the current values of the objects.

use crate::edit::Edit;
use animation_types::{
    Curves, Evaluator, Target, ValueKind, nearest_angles, read, simplest_angles,
};
use editor_api::WorldView;
use engine_api::Extensions;
use engine_api::ecs::Entity;
use std::collections::BTreeSet;

/// A property to key.
#[derive(Clone, Debug, PartialEq)]
pub struct Wanted {
    pub entity: Entity,
    pub component: String,
    pub property: String,
    /// A single number of it, or all of them.
    pub channel: Option<u32>,
}

impl Wanted {
    pub fn whole(entity: Entity, component: &str, property: &str) -> Self {
        Self {
            entity,
            component: component.to_owned(),
            property: property.to_owned(),
            channel: None,
        }
    }

    pub fn curve(entity: Entity, target: &Target) -> Self {
        Self {
            channel: Some(target.channel),
            ..Self::whole(entity, &target.component, &target.property)
        }
    }

    fn target(&self, channel: u32) -> Target {
        Target {
            component: self.component.clone(),
            property: self.property.clone(),
            channel,
        }
    }
}

/// The new keys are the only selected ones.
pub fn insert(world: WorldView, frame: f32, wanted: &[Wanted]) -> Edit {
    let mut edit = Edit::default();
    let extensions = world.resource::<Extensions>();
    let evaluator = extensions.as_deref().map(Evaluator::new);
    for wanted in wanted {
        let Some(values) = current(world, evaluator.as_ref(), wanted, frame) else {
            continue;
        };
        edit.load(world, wanted.entity);
        let curves = edit.curves.entry(wanted.entity).or_default();
        for (channel, value) in (0..).zip(values) {
            if wanted.channel.is_some_and(|wanted| wanted != channel) {
                continue;
            }
            let target = wanted.target(channel);
            let curve = curves.get_or_add(&target);
            if !curve.is_locked {
                let keys = BTreeSet::from([curve.insert(frame, value)]);
                edit.keys.set(wanted.entity, &target, keys);
            }
        }
    }
    edit
}

/// The numbers of a property now.
fn current(
    world: WorldView,
    evaluator: Option<&Evaluator>,
    wanted: &Wanted,
    frame: f32,
) -> Option<Vec<f32>> {
    let mut found = None;
    world.inspect(wanted.entity, &wanted.component, |component| {
        found = read(component, &wanted.property);
    });
    let found = found?;
    let angles = <[f32; 3]>::try_from(found.values.as_slice());
    let (ValueKind::Rotation, Ok(angles)) = (found.kind, angles) else {
        return Some(found.values);
    };
    // The curves may have gone around several times.
    let curves = world.get::<Curves>(wanted.entity);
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
