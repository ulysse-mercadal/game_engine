//! Changes to the selected keys. Nothing here draws anything.

use crate::session::{Copied, CurveSet, KeySet, Session};
use animation_types::{Curve, Curves, Easing, HandleKind, Key, Playback, Target};
use editor_api::egui::Id;
use editor_api::{Commands, WorldView};
use engine_api::ecs::{Component, Entity, World};
use engine_api::{Batch, Command, CommandError, RemoveComponent, SetComponent};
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

impl KeyChange {
    pub fn apply(&self, key: &mut Key) {
        match self {
            Self::Interpolation(id) => key.interpolation.clone_from(id),
            Self::Easing(easing) => key.easing = *easing,
            Self::Handles(kind) => (key.left.kind, key.right.kind) = (*kind, *kind),
            Self::Handle(true, kind) => key.right.kind = *kind,
            Self::Handle(false, kind) => key.left.kind = *kind,
        }
    }
}

impl Edit {
    /// The curves with selected keys.
    pub fn of_keys(world: WorldView, keys: &KeySet) -> Self {
        let mut edit = Self {
            curves: BTreeMap::new(),
            keys: keys.clone(),
        };
        keys.entities().for_each(|entity| edit.load(world, entity));
        edit
    }

    /// Some curves. The keys stay selected.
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
    pub fn load(&mut self, world: WorldView, entity: Entity) {
        let curves = self.curves.entry(entity);
        curves.or_insert_with(|| {
            let curves = world.get::<Curves>(entity);
            curves.map_or_else(Curves::default, |curves| (*curves).clone())
        });
    }

    /// Calls `change` with each curve that has selected keys, and can be changed. It returns
    /// their new positions.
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

    pub fn delete_keys(&mut self) {
        self.each(|_, curve, chosen| {
            curve.remove(chosen);
            BTreeSet::new()
        });
    }

    pub fn change_keys(&mut self, change: &KeyChange) {
        self.each(|_, curve, chosen| curve.change(chosen, |_, key| change.apply(key)));
    }

    /// Changes whole curves.
    pub fn change_curves(&mut self, chosen: &CurveSet, mut change: impl FnMut(&mut Curve)) {
        for (entity, target) in chosen.iter() {
            let curves = self.curves.get_mut(&entity);
            if let Some(curve) = curves.and_then(|curves| curves.get_mut(target)) {
                change(curve);
            }
        }
    }

    pub fn delete_curves(&mut self, chosen: &CurveSet) {
        for (entity, curves) in &mut self.curves {
            let is_kept = |it: &Curve| it.is_locked || !chosen.contains(*entity, &it.target);
            curves.0.retain(is_kept);
        }
    }

    /// Adds copied keys, the first of them at `frame`. They become the selected ones. `goals`
    /// are the entities that receive those that come from a single one.
    pub fn paste(&mut self, world: WorldView, copied: &[Copied], goals: &[Entity], frame: f32) {
        let first = copied.iter().map(|it| it.key.frame);
        let first = first.fold(f32::INFINITY, f32::min);
        let sources: BTreeSet<_> = copied.iter().map(|it| it.entity).collect();
        let mut added: BTreeMap<(Entity, &Target), Vec<Key>> = BTreeMap::new();
        for it in copied {
            let own = [it.entity];
            let goals = match sources.len() == 1 && !goals.is_empty() {
                true => goals,
                false => &own[..],
            };
            for goal in goals.iter().filter(|goal| world.is_alive(**goal)) {
                let mut key = it.key.clone();
                key.frame += frame - first;
                added.entry((*goal, &it.target)).or_default().push(key);
            }
        }
        self.keys.clear();
        for ((entity, target), keys) in added {
            self.load(world, entity);
            let curves = self.curves.entry(entity).or_default();
            // The object may not have what the curve moves.
            if curves.get(target).is_none()
                && !world
                    .components_of(entity)
                    .contains(&target.component.as_str())
            {
                continue;
            }
            let curve = curves.get_or_add(target);
            if !curve.is_locked {
                let positions = curve.merge(keys);
                self.keys.set(entity, target, positions);
            }
        }
    }

    /// Whether the scene already is like this.
    fn is_done(&self, world: WorldView, entity: Entity, curves: &Curves) -> bool {
        match world.get::<Curves>(entity) {
            Some(current) => *current == *curves,
            None => curves.0.is_empty(),
        }
    }

    /// The commands that write what is different.
    pub fn write(&self, world: WorldView) -> Vec<Box<dyn Command>> {
        let mut commands: Vec<Box<dyn Command>> = Vec::new();
        for (entity, curves) in &self.curves {
            if !world.is_alive(*entity) || self.is_done(world, *entity, curves) {
                continue;
            }
            let has_playback = world.components_of(*entity).contains(&Playback::ID);
            if !curves.0.is_empty() {
                commands.push(Box::new(SetComponent::new(*entity, curves)));
                if !has_playback {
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

    /// Shows the curves without changing the scene for the user.
    pub fn preview(&self, world: WorldView, commands: &mut Commands) {
        for (entity, curves) in &self.curves {
            if world.is_alive(*entity) && !self.is_done(world, *entity, curves) {
                commands.preview(ShowCurves(*entity, curves.clone()));
            }
        }
    }

    /// Takes back what was only shown, before a real change.
    pub fn restore(&self, world: WorldView, commands: &mut Commands) {
        self.preview(world, commands);
    }

    /// Writes what is different from `original`, which is what the scene has once it is
    /// restored.
    pub fn run_from(
        &self,
        original: &Self,
        commands: &mut Commands,
        label: &str,
        gesture: Option<Id>,
    ) {
        let curves = self.curves.iter();
        let changed = curves.filter(|(entity, curves)| original.curves.get(entity) != Some(curves));
        let changes = changed.map(|(entity, curves)| SetComponent::new(*entity, curves));
        let changes = Batch::of(changes);
        match gesture {
            _ if changes.0.is_empty() => {}
            Some(gesture) => commands.drag(gesture, label, changes),
            None => commands.run(label, changes),
        }
    }

    /// Changes the scene, and selects the keys.
    pub fn run(
        self,
        world: WorldView,
        commands: &mut Commands,
        session: &mut Session,
        label: &str,
    ) {
        let changes = self.write(world);
        if !changes.is_empty() {
            commands.run(label, Batch(changes));
        }
        session.select(self.keys);
    }
}

/// Replaces curves at each move of the mouse: nothing is converted to be saved.
struct ShowCurves(Entity, Curves);

impl Command for ShowCurves {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        let Self(entity, curves) = *self;
        let shown = world.get_mut::<Curves>(entity);
        let mut shown = shown.ok_or_else(|| CommandError::new("the object is not animated"))?;
        let old = std::mem::replace(&mut *shown, curves);
        Ok(Box::new(Self(entity, old)))
    }
}

/// The selected keys, for later.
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

/// Moves a key away from `pivot`, or closer. A factor below 0 also turns it around.
pub fn scale(key: &mut Key, pivot: Vec2, factors: Vec2) {
    let point = pivot + (key.point() - pivot) * factors;
    (key.frame, key.value) = (point.x, point.y);
    key.left.offset *= factors;
    key.right.offset *= factors;
    if factors.x < 0.0 {
        std::mem::swap(&mut key.left, &mut key.right);
    }
}
