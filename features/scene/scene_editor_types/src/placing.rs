//! What the user and AIs can do to the place of objects.

use crate::{ObjectBefore, ObjectChange, place_objects};
use bevy_reflect::Reflect;
use editor_api::ui_kit::tr;
use editor_api::{Action, ActionContext, ActionError, WorldView};
use engine_api::ecs::{Component, Entity};
use glam::Vec3;
use scene_types::{GlobalTransform, Transform};

/// Moves objects from where they are.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "scene.move")]
pub struct Move {
    /// Those to move, or the selected ones if there is none.
    pub objects: Vec<Entity>,
    /// How far along each axis of the world, in meters. Y is up.
    pub by: Vec3,
}

impl Action for Move {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        ctx.objects(&self.objects).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        change(ctx, &self.objects, "Move", |_| ObjectChange::Move(self.by))
    }
}

/// Turns objects together around a point, from how they are.
#[derive(Component, Reflect, Clone, Debug)]
#[component(id = "scene.turn")]
pub struct Turn {
    /// Those to turn, or the selected ones if there is none.
    pub objects: Vec<Entity>,
    /// What to turn around, in the world. Its length does not matter.
    pub axis: Vec3,
    /// In degrees. When the axis points at the eye, things turn the other way than a clock.
    pub angle: f32,
    /// The point of the world that does not move, or the middle of the objects.
    pub center: Option<Vec3>,
}

impl Default for Turn {
    fn default() -> Self {
        Self {
            objects: Vec::new(),
            axis: Vec3::Y,
            angle: 90.0,
            center: None,
        }
    }
}

impl Action for Turn {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        ctx.objects(&self.objects).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let axis = self.axis.try_normalize();
        let axis = axis.ok_or_else(|| ActionError::new(tr("The axis has no direction")))?;
        let world = ctx.world;
        change(ctx, &self.objects, "Rotate", |objects| ObjectChange::Turn {
            center: self.center.unwrap_or_else(|| middle(world, objects)),
            axis,
            angle: self.angle.to_radians(),
        })
    }
}

/// Makes objects larger or smaller, each one from its own origin.
#[derive(Component, Reflect, Clone, Debug)]
#[component(id = "scene.scale")]
pub struct Resize {
    /// Those to change, or the selected ones if there is none.
    pub objects: Vec<Entity>,
    /// What multiplies the size on each axis of the object: 1 keeps it, 2 doubles it.
    pub by: Vec3,
}

impl Default for Resize {
    fn default() -> Self {
        Self {
            objects: Vec::new(),
            by: Vec3::ONE,
        }
    }
}

impl Action for Resize {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        ctx.objects(&self.objects).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        change(ctx, &self.objects, "Resize", |_| {
            ObjectChange::Scale(self.by)
        })
    }
}

/// Gives objects an exact place, rotation and size, each one its own.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "scene.place")]
pub struct PlaceObjects {
    /// One for each object.
    pub places: Vec<ObjectPlace>,
}

/// Where to put an object.
#[derive(Reflect, Clone, Debug)]
pub struct ObjectPlace {
    pub object: Entity,
    /// From its parent if it has one. An object is not turned and keeps the size of its mesh if this does not say so.
    pub transform: Transform,
}

impl Action for PlaceObjects {
    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let objects: Vec<_> = self.places.iter().map(|place| place.object).collect();
        if !objects.is_empty() {
            ctx.objects(&objects)?;
        }
        let label = self.label(ctx.world);
        let places = self.places.into_iter();
        let places = places.map(|place| (place.object, place.transform));
        if let Some(changes) = place_objects(ctx.world, places) {
            ctx.commands.run(tr(label), changes);
        }
        Ok(())
    }
}

impl PlaceObjects {
    /// What the change looks like for the user. Turning several objects moves them too.
    ///
    /// # Arguments
    ///
    /// * `world` - Where the objects are.
    fn label(&self, world: WorldView) -> &'static str {
        let differs = |has_changed: fn(&Transform, &Transform) -> bool| {
            self.places.iter().any(|place| {
                let current = world.get::<Transform>(place.object);
                current.is_some_and(|current| has_changed(&current, &place.transform))
            })
        };
        if differs(|old, new| old.scale != new.scale) {
            "Resize"
        } else if differs(|old, new| old.rotation != new.rotation) {
            "Rotate"
        } else {
            "Move"
        }
    }
}

/// Changes the place of objects in the world, as one change.
///
/// # Arguments
///
/// * `ctx` - What runs it.
/// * `given` - The objects of the settings.
/// * `label` - What the user reads.
/// * `find` - Gets the objects to change, and tells what to do with them.
fn change(
    ctx: &mut ActionContext,
    given: &[Entity],
    label: &'static str,
    find: impl FnOnce(&[ObjectBefore]) -> ObjectChange,
) -> Result<(), ActionError> {
    let objects = ObjectBefore::of_all(ctx.world, &ctx.objects(given)?);
    let change = find(&objects);
    let places = objects.iter().map(|it| (it.entity, it.after(change)));
    if let Some(changes) = place_objects(ctx.world, places) {
        ctx.commands.run(tr(label), changes);
    }
    Ok(())
}

/// The point in the middle of objects.
///
/// # Arguments
///
/// * `world` - Where they are.
/// * `objects` - Those to look at.
fn middle(world: WorldView, objects: &[ObjectBefore]) -> Vec3 {
    let places = objects.iter();
    let places = places.filter_map(|it| world.get::<GlobalTransform>(it.entity));
    let places: Vec<_> = places.map(|place| place.position()).collect();
    places.iter().sum::<Vec3>() / places.len().max(1) as f32
}
