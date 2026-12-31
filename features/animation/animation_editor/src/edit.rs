//! Changes to the selected keys. Nothing here draws anything.

use crate::key_actions::{NewKey, NewKeys, check_property};
use crate::session::{Copied, CurveSet, KeySet, Session};
use animation_types::{Curve, Curves, Easing, HandleKind, Key, Playback, Target};
use editor_api::{ActionContext, WorldView};
use engine_api::ecs::{Component, Entity};
use engine_api::{Batch, Command, RemoveComponent, SetComponent};
use glam::Vec2;
use std::collections::{BTreeMap, BTreeSet};

/// The curves of some entities, and the keys selected on them, before they are written.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Edit {
    pub curves: BTreeMap<Entity, Curves>,
    pub keys: KeySet,
}

/// What to give to the selected keys.
#[derive(Clone, Debug, PartialEq)]
pub enum KeyChange {
    Interpolation(String),
    Easing(Easing),
    /// On both sides.
    Handles(HandleKind),
    /// On the right side, or on the left one.
    Handle(bool, HandleKind),
}

impl Edit {
    /// Prepares to change the curves that have selected keys.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `keys` - The selected keys.
    pub fn of_keys(world: WorldView, keys: &KeySet) -> Self {
        let mut edit = Self {
            curves: BTreeMap::new(),
            keys: keys.clone(),
        };
        keys.entities().for_each(|entity| edit.load(world, entity));
        edit
    }

    /// Prepares to change some curves. The keys stay selected.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `curves` - The curves.
    /// * `keys` - The selected keys.
    pub fn of_curves(world: WorldView, curves: &CurveSet, keys: &KeySet) -> Self {
        let mut edit = Self {
            curves: BTreeMap::new(),
            keys: keys.clone(),
        };
        curves
            .iter()
            .for_each(|(entity, _)| edit.load(world, entity));
        edit
    }

    /// Prepares to change the curves of an entity, which may not have any yet.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `entity` - The entity.
    pub fn load(&mut self, world: WorldView, entity: Entity) {
        let curves = self.curves.entry(entity);
        curves.or_insert_with(|| {
            let curves = world.get::<Curves>(entity);
            curves.map_or_else(Curves::default, |curves| (*curves).clone())
        });
    }

    /// Changes each curve that has selected keys. Those that are locked stay as they
    /// are.
    ///
    /// # Arguments
    ///
    /// * `change` - Changes the curve of an entity, from the positions of its selected
    ///   keys. Returns their new positions.
    pub fn each(
        &mut self,
        mut change: impl FnMut(Entity, &mut Curve, &BTreeSet<usize>) -> BTreeSet<usize>,
    ) {
        let keys = std::mem::take(&mut self.keys);
        for (entity, target, chosen) in keys.iter() {
            let curves = self.curves.get_mut(&entity);
            let Some(curve) = curves.and_then(|curves| curves.get_mut(target)) else {
                continue;
            };
            let chosen = match curve.is_locked {
                true => chosen.clone(),
                false => change(entity, curve, chosen),
            };
            self.keys.set(entity, target, chosen);
        }
    }

    /// Changes whole curves, locked or not.
    ///
    /// # Arguments
    ///
    /// * `chosen` - The curves.
    /// * `change` - Changes one of them.
    pub fn change_curves(&mut self, chosen: &CurveSet, mut change: impl FnMut(&mut Curve)) {
        for (entity, target) in chosen.iter() {
            let curves = self.curves.get_mut(&entity);
            if let Some(curve) = curves.and_then(|curves| curves.get_mut(target)) {
                change(curve);
            }
        }
    }

    /// Removes curves. Those that are locked stay.
    ///
    /// # Arguments
    ///
    /// * `chosen` - The curves.
    pub fn delete_curves(&mut self, chosen: &CurveSet) {
        for (entity, curves) in &mut self.curves {
            let is_kept = |it: &Curve| it.is_locked || !chosen.contains(*entity, &it.target);
            curves.0.retain(is_kept);
        }
    }

    /// Whether the scene already is like this.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `entity` - The entity.
    /// * `curves` - The curves that it should have.
    fn is_done(&self, world: WorldView, entity: Entity, curves: &Curves) -> bool {
        match world.get::<Curves>(entity) {
            Some(current) => *current == *curves,
            None => curves.0.is_empty(),
        }
    }

    /// The commands that write what is different. An entity gets a playback with its
    /// first curve, and loses it with the last one.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    pub fn write(&self, world: WorldView) -> Vec<Box<dyn Command>> {
        let mut commands: Vec<Box<dyn Command>> = Vec::new();
        for (entity, curves) in &self.curves {
            if !world.is_alive(*entity) || self.is_done(world, *entity, curves) {
                continue;
            }
            let has_playback = world.components_of(*entity).contains(&Playback::ID);
            if !curves.0.is_empty() {
                commands.push(Box::new(SetComponent::new(*entity, curves)));
                let was_animated = world.get::<Curves>(*entity);
                let was_animated = was_animated.is_some_and(|curves| !curves.0.is_empty());
                if !was_animated && !has_playback {
                    let playback = Playback::default();
                    commands.push(Box::new(SetComponent::new(*entity, &playback)));
                }
                continue;
            }
            commands.push(Box::new(RemoveComponent::new::<Curves>(*entity)));
            if has_playback {
                commands.push(Box::new(RemoveComponent::new::<Playback>(*entity)));
            }
        }
        commands
    }

    /// Changes the scene, and selects the keys.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What runs the action.
    /// * `label` - What the user reads.
    pub fn run(self, ctx: &mut ActionContext, label: &str) {
        let changes = self.write(ctx.world);
        if !changes.is_empty() {
            ctx.commands.run(label, Batch(changes));
        }
        let session = ctx.session.get_or_default::<Session>();
        session.select(self.keys);
    }
}

/// The keys that copies become, the first of them at a frame.
///
/// An object that does not have what a curve moves does not receive its keys.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `copied` - What the user copied.
/// * `goals` - The objects that receive the keys that come from a single one.
/// * `frame` - Where the first one goes.
pub fn paste(world: WorldView, copied: &[Copied], goals: &[Entity], frame: f32) -> Vec<NewKeys> {
    let first = copied.iter().map(|it| it.key.frame);
    let first = first.fold(f32::INFINITY, f32::min);
    let sources: BTreeSet<_> = copied.iter().map(|it| it.entity).collect();
    let mut added: BTreeMap<(Entity, &Target), Vec<NewKey>> = BTreeMap::new();
    for it in copied {
        let own = [it.entity];
        let goals = match sources.len() == 1 && !goals.is_empty() {
            true => goals,
            false => &own[..],
        };
        let goals = goals
            .iter()
            .filter(|goal| check_property(world, **goal, &it.target).is_ok());
        for goal in goals {
            let mut key = it.key.clone();
            key.frame += frame - first;
            added
                .entry((*goal, &it.target))
                .or_default()
                .push(key.into());
        }
    }
    let added = added.into_iter();
    let added = added.map(|((object, target), keys)| NewKeys {
        object,
        curve: target.clone(),
        keys,
    });
    added.collect()
}

/// The selected keys, for later.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `keys` - The selected keys.
pub fn copy(world: WorldView, keys: &KeySet) -> Vec<Copied> {
    let edit = Edit::of_keys(world, keys);
    let mut copied = Vec::new();
    for (entity, target, chosen) in edit.keys.iter() {
        let curve = edit.curves.get(&entity).and_then(|it| it.get(target));
        let all = curve.map_or(&[][..], |curve| &curve.keys);
        let chosen = chosen.iter().filter_map(|index| all.get(*index));
        copied.extend(chosen.map(|key| Copied {
            entity,
            target: target.clone(),
            key: key.clone(),
        }));
    }
    copied
}

/// Moves a key away from a point, or closer. A factor below 0 also turns it around.
///
/// # Arguments
///
/// * `key` - The key.
/// * `pivot` - The point, which does not move.
/// * `factors` - How many times farther, in time and in value.
pub fn scale(key: &mut Key, pivot: Vec2, factors: Vec2) {
    let point = pivot + (key.point() - pivot) * factors;
    (key.frame, key.value) = (point.x, point.y);
    key.left.offset *= factors;
    key.right.offset *= factors;
    if factors.x < 0.0 {
        std::mem::swap(&mut key.left, &mut key.right);
    }
}
