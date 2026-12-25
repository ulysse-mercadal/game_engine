//! Moving and scaling keys with the mouse, before the user accepts it.

use crate::edit::{Edit, scale};
use animation_types::{Key, Target};
use editor_api::WorldView;
use engine_api::ecs::Entity;
use glam::{Vec2, vec2};
use std::collections::BTreeMap;

/// Values are those that the user reads, which are not always those of the curves, see
/// [`Channel::factor`](crate::shown::Channel::factor).
pub struct Transform {
    pub kind: Kind,
    /// Before it started.
    pub original: Edit,
    /// How much larger the user reads the values of these curves.
    factors: BTreeMap<(Entity, Target), f32>,
    /// Of the mouse, when it started.
    start: Vec2,
    /// Ends when the button of the mouse is released, and not with a click.
    pub is_held: bool,
    /// The only direction where something moves.
    pub only: Option<Direction>,
    /// The number that the user writes instead of moving the mouse.
    pub typed: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Move,
    /// Moves copies, and leaves the keys.
    Duplicate,
    /// Around a point.
    Scale(Vec2),
    /// Pulls a handle of a key.
    Handle(Entity, Target, usize, bool),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Time,
    Value,
}

/// What the mouse and the keyboard say now.
#[derive(Clone, Copy, Debug, Default)]
pub struct Pull {
    pub mouse: Vec2,
    /// Of a point of the screen, to compare both directions.
    pub units: Vec2,
    /// Stops on whole frames.
    pub snaps: bool,
}

impl Transform {
    pub fn new(
        kind: Kind,
        original: Edit,
        factors: BTreeMap<(Entity, Target), f32>,
        start: Vec2,
    ) -> Self {
        Self {
            kind,
            original,
            factors,
            start,
            is_held: false,
            only: None,
            typed: String::new(),
        }
    }

    pub fn is_possible(&self, world: WorldView) -> bool {
        let mut entities = self.original.curves.keys();
        !self.original.keys.is_empty() && entities.all(|entity| world.is_alive(*entity))
    }

    /// What the curves become.
    pub fn apply(&self, pull: Pull) -> Edit {
        let mut edit = self.original.clone();
        match &self.kind {
            Kind::Move | Kind::Duplicate => {
                let moved = self.moved(pull);
                let is_copy = self.kind == Kind::Duplicate;
                edit.each(|entity, curve, chosen| {
                    let factor = self.factor(entity, &curve.target);
                    let by = moved / vec2(1.0, factor);
                    let change = |key: &mut Key| {
                        key.frame += by.x;
                        key.value += by.y;
                    };
                    if !is_copy {
                        return curve.change(chosen, |_, key| change(key));
                    }
                    let copies = curve.keys.iter().enumerate();
                    let copies = copies.filter(|(index, _)| chosen.contains(index));
                    let mut copies: Vec<_> = copies.map(|(_, key)| key.clone()).collect();
                    copies.iter_mut().for_each(change);
                    curve.merge(copies)
                });
            }
            Kind::Scale(pivot) => {
                let factors = self.scaled(*pivot, pull);
                let snaps = pull.snaps && factors.x != 1.0 && self.number().is_none();
                edit.each(|entity, curve, chosen| {
                    let factor = self.factor(entity, &curve.target);
                    let pivot = *pivot / vec2(1.0, factor);
                    curve.change(chosen, |_, key| {
                        scale(key, pivot, factors);
                        if snaps {
                            key.frame = key.frame.round();
                        }
                    })
                });
            }
            Kind::Handle(entity, target, index, is_right) => {
                let moved = self.moved(pull) / vec2(1.0, self.factor(*entity, target));
                let curves = edit.curves.get_mut(entity);
                let curve = curves.and_then(|curves| curves.get_mut(target));
                if let Some(curve) = curve.filter(|curve| !curve.is_locked) {
                    if let Some(key) = curve.keys.get_mut(*index) {
                        let handle = if *is_right { key.right } else { key.left };
                        key.move_handle(*is_right, handle.offset + moved);
                    }
                    curve.update();
                }
            }
        }
        edit
    }

    fn factor(&self, entity: Entity, target: &Target) -> f32 {
        let factor = self.factors.get(&(entity, target.clone()));
        factor.copied().unwrap_or(1.0)
    }

    /// The number that the user wrote, if it is one.
    pub fn number(&self) -> Option<f32> {
        self.typed.parse().ok()
    }

    /// What the user reads while it goes on.
    pub fn describe(&self, pull: Pull) -> String {
        if let Kind::Scale(pivot) = self.kind {
            let factors = self.scaled(pivot, pull);
            let factor = match self.only {
                Some(Direction::Value) => factors.y,
                _ => factors.x,
            };
            return format!("× {factor:.3}");
        }
        let moved = self.moved(pull);
        let decimals = if moved.x.fract() == 0.0 { 0 } else { 2 };
        let frames = format!("{:+.decimals$}", moved.x);
        match self.only {
            Some(Direction::Time) => frames,
            Some(Direction::Value) => format!("{:+.3}", moved.y),
            None => format!("{frames}   {:+.3}", moved.y),
        }
    }

    fn moved(&self, pull: Pull) -> Vec2 {
        if let Some(number) = self.number() {
            return match self.only {
                Some(Direction::Value) => vec2(0.0, number),
                _ => vec2(number, 0.0),
            };
        }
        let mut moved = pull.mouse - self.start;
        if pull.snaps && !matches!(self.kind, Kind::Handle(..)) {
            moved.x = moved.x.round();
        }
        match self.only {
            None => moved,
            Some(Direction::Time) => vec2(moved.x, 0.0),
            Some(Direction::Value) => vec2(0.0, moved.y),
        }
    }

    fn scaled(&self, pivot: Vec2, pull: Pull) -> Vec2 {
        let factor = self.number().unwrap_or_else(|| {
            let [from, to] = [self.start, pull.mouse].map(|it| (it - pivot) / pull.units);
            // Towards the other side of the point, it is turned around.
            match self.only {
                Some(Direction::Time) => ratio(to.x, from.x),
                Some(Direction::Value) => ratio(to.y, from.y),
                None => ratio(to.length(), from.length()),
            }
        });
        match self.only {
            None => Vec2::splat(factor),
            Some(Direction::Time) => vec2(factor, 1.0),
            Some(Direction::Value) => vec2(1.0, factor),
        }
    }
}

/// How many times farther. A mouse that starts on the point would make it huge.
fn ratio(to: f32, from: f32) -> f32 {
    /// In points.
    const CLOSEST: f32 = 10.0;
    let from = match from.abs() < CLOSEST {
        true => CLOSEST.copysign(from),
        false => from,
    };
    to / from
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::KeySet;
    use animation_types::{Curve, Curves, Handle, HandleKind};
    use engine_api::ecs::World;

    /// A transform of the keys at these positions, of a curve with keys at the frames 0, 10
    /// and 20. Its values are read `factor` times larger.
    fn transform(kind: Kind, chosen: &[usize], factor: f32) -> Transform {
        let entity = World::default().spawn(()).unwrap();
        let target = Target::default();
        let mut curve = Curve::new(target.clone());
        for frame in [0.0, 10.0, 20.0] {
            curve.insert(frame, frame);
        }
        let mut original = Edit {
            curves: BTreeMap::from([(entity, Curves(vec![curve]))]),
            keys: KeySet::default(),
        };
        for index in chosen {
            original.keys.add(entity, &target, *index);
        }
        let factors = BTreeMap::from([((entity, target), factor)]);
        Transform::new(kind, original, factors, Vec2::ZERO)
    }

    fn pulled(x: f32, y: f32) -> Pull {
        Pull {
            mouse: vec2(x, y),
            units: Vec2::ONE,
            snaps: true,
        }
    }

    fn points(edit: &Edit) -> Vec<(f32, f32)> {
        let curves = edit.curves.values().next().unwrap();
        let keys = curves.0[0].keys.iter();
        keys.map(|key| (key.frame, key.value)).collect()
    }

    #[test]
    fn keys_move_by_whole_frames_and_by_what_the_user_reads() {
        let moved = transform(Kind::Move, &[1], 2.0).apply(pulled(3.4, 8.0));
        assert_eq!(points(&moved), [(0.0, 0.0), (13.0, 14.0), (20.0, 20.0)]);
        let mut only = transform(Kind::Move, &[1], 2.0);
        only.only = Some(Direction::Value);
        let moved = only.apply(pulled(3.4, 8.0));
        assert_eq!(points(&moved)[1], (10.0, 14.0));
        // What is written is not rounded.
        let mut typed = transform(Kind::Move, &[1], 2.0);
        typed.typed = "0.5".to_owned();
        assert_eq!(points(&typed.apply(pulled(3.4, 8.0)))[1], (10.5, 10.0));
    }

    #[test]
    fn copies_leave_the_keys_and_are_selected() {
        let copied = transform(Kind::Duplicate, &[0, 1], 1.0).apply(pulled(5.0, 0.0));
        let frames: Vec<_> = points(&copied).iter().map(|(frame, _)| *frame).collect();
        assert_eq!(frames, [0.0, 5.0, 10.0, 15.0, 20.0]);
        let (_, _, chosen) = copied.keys.iter().next().unwrap();
        assert_eq!(chosen.iter().copied().collect::<Vec<_>>(), [1, 3]);
    }

    #[test]
    fn scaling_can_turn_keys_around_with_their_handles() {
        let mut turned = transform(Kind::Scale(vec2(10.0, 0.0)), &[0, 1, 2], 1.0);
        turned.only = Some(Direction::Time);
        turned.typed = "-1".to_owned();
        for curves in turned.original.curves.values_mut() {
            let kind = HandleKind::Free;
            let offset = vec2(2.0, 5.0);
            curves.0[0].keys[1].right = Handle { kind, offset };
        }
        let edit = turned.apply(pulled(0.0, 0.0));
        assert_eq!(points(&edit), [(0.0, 20.0), (10.0, 10.0), (20.0, 0.0)]);
        let curves = edit.curves.values().next().unwrap();
        assert_eq!(curves.0[0].keys[1].left.offset, vec2(-2.0, 5.0));
    }

    #[test]
    fn a_handle_is_pulled_from_where_it_was() {
        let of = |transform: &Transform| {
            let (entity, target) = transform.factors.keys().next().unwrap().clone();
            Kind::Handle(entity, target, 1, true)
        };
        let mut pull = transform(Kind::Move, &[1], 2.0);
        pull.kind = of(&pull);
        let handle = |edit: &Edit| edit.curves.values().next().unwrap().0[0].keys[1].right;
        let before = handle(&pull.original);
        let after = handle(&pull.apply(pulled(1.0, 4.0)));
        assert!((after.offset - before.offset - vec2(1.0, 2.0)).length() < 1e-4);
        assert_eq!(after.kind, HandleKind::Aligned);
    }
}
