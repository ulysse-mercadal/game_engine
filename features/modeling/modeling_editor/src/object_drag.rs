//! Moves, turns and resizes objects as the vertices of a mesh, with the same keys.

use crate::magnet::Stops;
use crate::motion::{End, Motion};
use crate::operation_handles::{degrees, distance, factor};
use crate::targets::{Sight, Targets, with_children};
use editor_api::egui::{Pos2, Ui};
use engine_api::ecs::Entity;
use engine_api::{Batch, SetComponent};
use glam::{Affine3A, Mat3, Vec3};
use modeling_editor_types::{Cursor, HeldAxis, Pivot, StartMotion, chosen_axes};
use modeling_types::{Gesture, Limit};
use scene_editor_types::{ObjectBefore, ObjectChange, ObjectPlace, PlaceObjects, ToolContext};
use scene_types::{GlobalTransform, Transform};
use std::collections::HashMap;

/// A size of 0 could not be changed anymore.
const SMALLEST: f32 = 0.001;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Move,
    Turn,
    Resize,
}

pub struct ObjectDrag {
    kind: Kind,
    objects: Vec<ObjectBefore>,
    motion: Motion,
    /// Of the main object.
    place: Affine3A,
    /// What gives the local axes. Sizes are always along those of the object.
    axes: Affine3A,
    pivot_kind: Pivot,
    /// What the mouse gives now, to read beside it.
    value: Option<String>,
    /// The point that the user chose to turn around, even for a movement.
    pivot: Vec3,
    /// The objects with what is below them, where they were.
    moving: HashMap<Entity, Affine3A>,
    /// What a movement can stop on, once it is looked for.
    targets: Option<Targets>,
}

impl Kind {
    const ALL: [Self; 3] = [Self::Move, Self::Turn, Self::Resize];

    /// What the same operation of a mesh does to objects. `None` for the other operations.
    ///
    /// # Arguments
    ///
    /// * `operation` - The id of the operation.
    pub fn of(operation: &str) -> Option<Self> {
        let mut kinds = Self::ALL.into_iter();
        kinds.find(|kind| kind.operation() == operation)
    }

    /// The id of the operation that does the same to a mesh.
    pub fn operation(self) -> &'static str {
        match self {
            Self::Move => "mesh.move",
            Self::Turn => "mesh.rotate",
            Self::Resize => "mesh.resize",
        }
    }
}

impl ObjectDrag {
    /// Starts to move, to turn or to resize the selected objects. `None` if nothing is
    /// selected.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What the tool can read and change.
    /// * `kind` - What the mouse does.
    /// * `pointer` - Where the mouse is.
    pub fn start(ctx: &mut ToolContext, kind: Kind, pointer: Pos2) -> Option<Self> {
        let main = ctx.selection.main()?;
        let place = ctx.world.get::<GlobalTransform>(main)?.affine;
        let objects = ObjectBefore::of_all(ctx.world, ctx.selection.entities());
        if objects.is_empty() {
            return None;
        }
        let cursor = ctx.session.get_or_default::<Cursor>().place;
        let pivot_kind = *ctx.session.get_or_default::<Pivot>();
        let places = objects.iter().map(ObjectBefore::position);
        let active = Some(place.translation.into());
        let pivot = pivot_kind.around(places.clone(), active, cursor);
        let center = match kind {
            Kind::Move => Pivot::Middle.around(places, None, cursor),
            Kind::Turn | Kind::Resize => pivot,
        };
        let axes = match kind {
            Kind::Resize => place,
            Kind::Move | Kind::Turn => chosen_axes(ctx, main, &place, None),
        };
        let moving = with_children(ctx.world, objects.iter().map(|it| it.entity));
        Some(Self {
            kind,
            objects,
            motion: Motion::new(center, pointer),
            place,
            axes,
            pivot_kind,
            value: None,
            pivot,
            moving,
            targets: None,
        })
    }

    /// The same, for a handle that the user pressed.
    ///
    /// # Arguments
    ///
    /// * `asked` - What the handle does.
    pub fn held_by(mut self, asked: &StartMotion) -> Self {
        if asked.center.is_some() {
            self.pivot_kind = Pivot::Middle;
        }
        self.motion = self.motion.held_by(asked);
        self
    }

    /// The same, held to an axis.
    ///
    /// # Arguments
    ///
    /// * `limit` - The axis. `None` to go anywhere.
    pub fn held_to(mut self, limit: Option<HeldAxis>) -> Self {
        self.motion = self.motion.held_to(limit);
        self
    }

    /// Where an object goes with a gesture. Objects that grow also go away from the center, unless each one is alone.
    ///
    /// # Arguments
    ///
    /// * `object` - The object, as it was.
    /// * `gesture` - The gesture.
    fn after(&self, object: &ObjectBefore, gesture: &Gesture) -> Transform {
        let is_alone = self.pivot_kind == Pivot::Each;
        let own = Gesture {
            center: if is_alone {
                object.position()
            } else {
                gesture.center
            },
            ..*gesture
        };
        let new = object.after(change(self.kind, &own, &self.place));
        if self.kind != Kind::Resize || is_alone {
            return new;
        }
        let away = object.position() - gesture.center;
        let moved = (gesture.factors() - Mat3::IDENTITY) * away;
        let mut grown = *object;
        grown.transform = new;
        grown.after(ObjectChange::Move(moved))
    }

    /// Follows the mouse. `None` once it ended.
    ///
    /// Until then, the objects are only shown where they go: the editor puts them back by itself. Sizes are always
    /// along the axes of the object.
    ///
    /// # Arguments
    ///
    /// * `ui` - The view.
    /// * `ctx` - What the tool can read and change.
    /// * `stops` - What to stop on. `None` to move freely.
    /// * `is_local` - Whether the first axis that the user holds to is one of the object.
    pub fn follow(
        mut self,
        ui: &Ui,
        ctx: &mut ToolContext,
        stops: Option<Stops>,
        is_local: bool,
    ) -> Option<Self> {
        if !self.objects.iter().all(|it| ctx.world.is_alive(it.entity)) {
            return None;
        }
        let is_local = is_local || self.kind == Kind::Resize;
        let end = ui.input(|input| {
            self.motion
                .follow(input, ctx.projection, &self.axes, is_local)
        });
        let steps = stops.map(|stops| stops.steps);
        let gesture = self.motion.gesture(ctx.projection, &self.axes, steps);
        let gesture = self.stopped(ctx, gesture, stops);
        self.value = Some(value(self.kind, &gesture));
        let new = self.objects.iter();
        let new = new.map(|it| (it.entity, self.after(it, &gesture)));
        let new: Vec<(Entity, Transform)> = new.collect();
        let Some(end) = end else {
            let new = new.iter().filter(|(_, place)| place.affine().is_finite());
            let places = new.map(|(entity, place)| SetComponent::new(*entity, place));
            ctx.commands.hold(Batch::of(places));
            self.motion.keep_inside(ui, ctx.view.rect);
            return Some(self);
        };
        let is_valid = new.iter().all(|(_, place)| place.affine().is_finite());
        if end == End::Accept && is_valid {
            let places = new.into_iter();
            let places = places.map(|(object, transform)| ObjectPlace { object, transform });
            ctx.commands.act(&PlaceObjects {
                places: places.collect(),
            });
        }
        None
    }

    /// The same gesture, which ends on what is under the mouse if the magnet finds something.
    ///
    /// # Arguments
    ///
    /// * `ctx` - Where the user works.
    /// * `gesture` - The gesture.
    /// * `stops` - What to stop on.
    fn stopped(&mut self, ctx: &ToolContext, gesture: Gesture, stops: Option<Stops>) -> Gesture {
        let magnet = stops.map(|stops| stops.magnet);
        let magnet = magnet.filter(|it| it.finds_meshes() && self.kind == Kind::Move);
        let Some(magnet) = magnet else {
            self.targets.iter_mut().for_each(Targets::let_go);
            return gesture;
        };
        let targets = self.targets.get_or_insert_with(|| {
            let active = self.place.translation.into();
            Targets::of_objects(ctx.world, &self.moving, self.pivot, active)
        });
        let sight = Sight {
            world: ctx.world,
            projection: ctx.projection,
            sees_through: false,
            pointer: self.motion.pointer_in_view(),
        };
        targets.stop(gesture, &magnet, sight)
    }

    /// What the movement stops on, in the world. `None` if it follows the mouse.
    pub fn target(&self) -> Option<Vec3> {
        self.targets.as_ref()?.found()
    }

    /// What the mouse gives now, to read beside it.
    pub fn value(&self) -> Option<String> {
        self.value.clone()
    }

    /// What the mouse does.
    pub fn kind(&self) -> Kind {
        self.kind
    }

    /// How the mouse moved.
    pub fn motion(&self) -> &Motion {
        &self.motion
    }

    /// What gives the local axes.
    pub fn axes(&self) -> &Affine3A {
        &self.axes
    }
}

/// What a gesture does to the objects.
///
/// To resize, it tells how much each axis of the object grows.
///
/// # Arguments
///
/// * `kind` - What the mouse does.
/// * `gesture` - The gesture.
/// * `place` - Where the main object was at the start.
fn change(kind: Kind, gesture: &Gesture, place: &Affine3A) -> ObjectChange {
    match kind {
        Kind::Move => ObjectChange::Move(gesture.offset(None)),
        Kind::Turn => {
            let (axis, angle) = gesture.turn();
            ObjectChange::Turn {
                center: gesture.center,
                axis,
                angle,
            }
        }
        Kind::Resize => {
            let factors = gesture.factors();
            let axes = [Vec3::X, Vec3::Y, Vec3::Z];
            let grown = axes.map(|axis| {
                let axis = place.transform_vector3(axis).normalize_or(axis);
                (factors * axis).dot(axis)
            });
            let grown = Vec3::from(grown);
            ObjectChange::Scale(grown.map(|it| match it.abs() < SMALLEST {
                true => SMALLEST,
                false => it,
            }))
        }
    }
}

/// What a gesture gives, to read.
///
/// # Arguments
///
/// * `kind` - What the mouse does.
/// * `gesture` - The gesture.
fn value(kind: Kind, gesture: &Gesture) -> String {
    match kind {
        Kind::Move => {
            let offset = gesture.offset(None);
            distance(match gesture.limit {
                Some(Limit::Axis(axis)) => offset.dot(axis),
                _ => offset.length(),
            })
        }
        Kind::Turn => degrees(gesture.turn().1),
        Kind::Resize => factor(gesture.typed.unwrap_or(gesture.scale)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Quat;

    #[test]
    fn an_object_grows_along_its_own_axis() {
        let place = Affine3A::from_quat(Quat::from_rotation_z(0.5));
        let gesture = Gesture {
            scale: 3.0,
            limit: Some(Limit::Axis(place.transform_vector3(Vec3::Y))),
            ..Gesture::default()
        };
        let ObjectChange::Scale(factors) = change(Kind::Resize, &gesture, &place) else {
            panic!("it is not a scale");
        };
        assert!(
            factors.distance(Vec3::new(1.0, 3.0, 1.0)) < 1e-5,
            "{factors}"
        );
    }

    #[test]
    fn a_written_angle_is_in_degrees() {
        let gesture = Gesture {
            typed: Some(90.0),
            limit: Some(Limit::Axis(Vec3::Y)),
            ..Gesture::default()
        };
        let turn = change(Kind::Turn, &gesture, &Affine3A::IDENTITY);
        let expected = ObjectChange::Turn {
            center: Vec3::ZERO,
            axis: Vec3::Y,
            angle: std::f32::consts::FRAC_PI_2,
        };
        assert_eq!(turn, expected);
    }

    #[test]
    fn the_mouse_turns_an_object_the_way_it_is_seen() {
        let from_behind = Gesture {
            angle: 0.5,
            view: Vec3::NEG_Z,
            limit: Some(Limit::Axis(Vec3::Z)),
            ..Gesture::default()
        };
        let ObjectChange::Turn { angle, .. } =
            change(Kind::Turn, &from_behind, &Affine3A::IDENTITY)
        else {
            panic!("it is not a turn");
        };
        assert_eq!(angle, -0.5);
    }
}
