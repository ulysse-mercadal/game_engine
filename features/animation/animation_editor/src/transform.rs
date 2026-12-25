//! Moving and scaling keys with the mouse, before the user accepts it.

use crate::edit::Edit;
use crate::key_actions::{CurveKeys, MoveHandle, MoveKeys, ScaleKeys};
use animation_types::Target;
use editor_api::{Action, PanelContext, WorldView};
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
    /// Starts to change some keys.
    ///
    /// # Arguments
    ///
    /// * `kind` - What the mouse does to them.
    /// * `original` - The curves before it, with the selected keys.
    /// * `factors` - How much larger the user reads the values of each curve.
    /// * `start` - Where the mouse is, as a frame and a value.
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

    /// Whether there is something to change, that is still there.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    pub fn is_possible(&self, world: WorldView) -> bool {
        let mut entities = self.original.curves.keys();
        !self.original.keys.is_empty() && entities.all(|entity| world.is_alive(*entity))
    }

    /// Does it, or shows what it would do. The action starts from the scene as it was.
    ///
    /// # Arguments
    ///
    /// * `pull` - What the mouse and the keyboard say.
    /// * `ctx` - What the editor gives to the panel.
    /// * `is_accepted` - Whether the user wants to keep it.
    pub fn act(&self, pull: Pull, ctx: &mut PanelContext, is_accepted: bool) {
        match self.kind {
            Kind::Move | Kind::Duplicate => send(ctx, &self.moving(pull), is_accepted),
            Kind::Scale(center) => send(ctx, &self.scaling(center, pull), is_accepted),
            Kind::Handle(..) => {
                if let Some(handle) = self.pulling(pull) {
                    send(ctx, &handle, is_accepted);
                }
            }
        }
    }

    /// The action that moves the keys, or copies of them.
    ///
    /// # Arguments
    ///
    /// * `pull` - What the mouse and the keyboard say.
    fn moving(&self, pull: Pull) -> MoveKeys {
        let by = self.moved(pull);
        MoveKeys {
            keys: CurveKeys::list(&self.original.keys),
            frames: by.x,
            value: by.y,
            is_copy: self.kind == Kind::Duplicate,
        }
    }

    /// The action that scales the keys.
    ///
    /// # Arguments
    ///
    /// * `center` - The point that does not move.
    /// * `pull` - What the mouse and the keyboard say.
    fn scaling(&self, center: Vec2, pull: Pull) -> ScaleKeys {
        let by = self.scaled(center, pull);
        ScaleKeys {
            keys: CurveKeys::list(&self.original.keys),
            center,
            by,
            rounds_frames: pull.snaps && by.x != 1.0 && self.number().is_none(),
        }
    }

    /// The action that moves the handle that the user pulls. `None` if it is not there.
    ///
    /// # Arguments
    ///
    /// * `pull` - What the mouse and the keyboard say.
    fn pulling(&self, pull: Pull) -> Option<MoveHandle> {
        let Kind::Handle(object, target, index, is_right) = &self.kind else {
            return None;
        };
        let curve = self.original.curves.get(object)?.get(target)?;
        let key = curve.keys.get(*index)?;
        let handle = if *is_right { key.right } else { key.left };
        let factor = vec2(1.0, self.factor(*object, target));
        Some(MoveHandle {
            keys: vec![CurveKeys {
                object: *object,
                curve: target.clone(),
                keys: vec![*index],
            }],
            is_right: *is_right,
            offset: handle.offset * factor + self.moved(pull),
        })
    }

    /// How much larger the user reads the values of a curve.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity that has it.
    /// * `target` - The curve.
    fn factor(&self, entity: Entity, target: &Target) -> f32 {
        let factor = self.factors.get(&(entity, target.clone()));
        factor.copied().unwrap_or(1.0)
    }

    /// The number that the user wrote, if it is one.
    pub fn number(&self) -> Option<f32> {
        self.typed.parse().ok()
    }

    /// What the user reads while it goes on.
    ///
    /// # Arguments
    ///
    /// * `pull` - What the mouse and the keyboard say.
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

    /// How far the keys go, as frames and a value. A number that the user wrote
    /// replaces the mouse.
    ///
    /// # Arguments
    ///
    /// * `pull` - What the mouse and the keyboard say.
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

    /// How many times farther the keys go, in time and in value. A number that the user
    /// wrote replaces the mouse.
    ///
    /// With a single direction, going to the other side of the point turns the keys
    /// around.
    ///
    /// # Arguments
    ///
    /// * `pivot` - The point that does not move.
    /// * `pull` - What the mouse and the keyboard say.
    fn scaled(&self, pivot: Vec2, pull: Pull) -> Vec2 {
        let factor = self.number().unwrap_or_else(|| {
            let [from, to] = [self.start, pull.mouse].map(|it| (it - pivot) / pull.units);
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

/// Does an action, or only shows what it would do.
///
/// # Arguments
///
/// * `ctx` - What the editor gives to the panel.
/// * `action` - What to do.
/// * `is_accepted` - Whether the user wants to keep it.
fn send<A: Action>(ctx: &mut PanelContext, action: &A, is_accepted: bool) {
    match is_accepted {
        true => ctx.commands.act(action),
        false => ctx.commands.preview_act(action),
    }
}

/// How many times farther the mouse is. If it starts on the point, that would be huge,
/// so it starts a bit farther.
///
/// # Arguments
///
/// * `to` - How far it is now, in points.
/// * `from` - How far it was, in points.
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
    use animation_types::{Curve, Curves};
    use engine_api::ecs::World;

    /// A transform of the keys at these positions, of a curve with keys at the frames 0, 10
    /// and 20. Its values are read `factor` times larger.
    ///
    /// # Arguments
    ///
    /// * `kind` - What the mouse does.
    /// * `chosen` - The positions.
    /// * `factor` - How much larger the user reads the values of the curve.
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

    /// What the mouse says at a place, when it stops on whole frames.
    ///
    /// # Arguments
    ///
    /// * `x` - The frame.
    /// * `y` - The value.
    fn pulled(x: f32, y: f32) -> Pull {
        Pull {
            mouse: vec2(x, y),
            units: Vec2::ONE,
            snaps: true,
        }
    }

    /// What is written is not rounded, unlike what the mouse says.
    #[test]
    fn keys_move_by_whole_frames_and_by_what_the_user_reads() {
        let by = |transform: &Transform| {
            let moving = transform.moving(pulled(3.4, 8.0));
            (moving.frames, moving.value)
        };
        let mut moved = transform(Kind::Move, &[1], 2.0);
        assert_eq!(by(&moved), (3.0, 8.0));
        moved.only = Some(Direction::Value);
        assert_eq!(by(&moved), (0.0, 8.0));
        moved.only = None;
        moved.typed = "0.5".to_owned();
        assert_eq!(by(&moved), (0.5, 0.0));
    }

    #[test]
    fn scaling_goes_on_whole_frames_unless_a_number_is_written() {
        let center = vec2(10.0, 0.0);
        let mut scaled = transform(Kind::Scale(center), &[0, 1, 2], 1.0);
        scaled.only = Some(Direction::Time);
        let scaling = scaled.scaling(center, pulled(30.0, 0.0));
        assert_eq!((scaling.by, scaling.rounds_frames), (vec2(-2.0, 1.0), true));
        scaled.typed = "-1".to_owned();
        let scaling = scaled.scaling(center, pulled(30.0, 0.0));
        assert_eq!(
            (scaling.by, scaling.rounds_frames),
            (vec2(-1.0, 1.0), false)
        );
    }

    #[test]
    fn a_handle_is_pulled_from_where_it_was() {
        let mut pull = transform(Kind::Move, &[1], 2.0);
        let (entity, target) = pull.factors.keys().next().unwrap().clone();
        let before = pull.original.curves[&entity].0[0].keys[1].right.offset;
        pull.kind = Kind::Handle(entity, target, 1, true);
        let after = pull.pulling(pulled(1.0, 4.0)).unwrap().offset;
        assert!((after - before * vec2(1.0, 2.0) - vec2(1.0, 4.0)).length() < 1e-4);
    }
}
