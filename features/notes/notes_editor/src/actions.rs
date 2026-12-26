use crate::marks::visible;
use crate::quiet::Quiet;
use bevy_reflect::Reflect;
use editor_api::ui_kit::tr;
use editor_api::{Action, ActionContext, ActionError};
use engine_api::ecs::{Component, Entity};
use engine_api::{SetComponent, Spawn};
use glam::Vec3;
use notes_types::{Notes, Stroke};
use scene_types::{GlobalTransform, Name, Transform};

/// Draws a line in the scene, for the user to remember or to understand something. The game does not
/// show it.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "notes.draw")]
pub struct DrawNote {
    /// The object that gets the line. Without one, the selected notes, or else the first visible ones
    /// of the scene. New notes appear if there are none.
    pub notes: Option<Entity>,
    /// At least two points, in the world. The first one is also the last if the line is closed.
    pub points: Vec<Vec3>,
}

impl Action for DrawNote {
    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        if self.points.len() < 2 || !self.points.iter().all(|point| point.is_finite()) {
            return Err(ActionError::new(tr("A note needs at least two points")));
        }
        let Some((entity, mut notes)) = self.target(ctx)? else {
            let notes = Notes {
                strokes: vec![Stroke {
                    points: self.points,
                }],
                ..Notes::default()
            };
            let spawn = Spawn::default()
                .with(&Name(tr("Notes").to_owned()))
                .with(&Transform::default())
                .with(&notes);
            ctx.commands.run(tr("Draw a note"), Quiet::new(spawn));
            return Ok(());
        };
        let place = ctx.world.get::<GlobalTransform>(entity);
        let to_notes = place
            .map(|place| place.affine.inverse())
            .unwrap_or_default();
        let points = self.points.iter();
        let points: Vec<_> = points.map(|it| to_notes.transform_point3(*it)).collect();
        if !points.iter().all(|point| point.is_finite()) {
            return Err(ActionError::new(tr("The object of the notes is flat")));
        }
        notes.strokes.push(Stroke { points });
        let command = Quiet::new(SetComponent::new(entity, &notes));
        ctx.commands.run(tr("Draw a note"), command);
        Ok(())
    }
}

impl DrawNote {
    /// The notes that get the line, or nothing if there are none yet.
    ///
    /// # Arguments
    ///
    /// * `ctx` - Where to look.
    ///
    /// # Errors
    ///
    /// Fails if the object that is asked for has no notes.
    fn target(&self, ctx: &ActionContext) -> Result<Option<(Entity, Notes)>, ActionError> {
        if let Some(entity) = self.notes {
            return Ok(Some((entity, notes_of(ctx, entity)?)));
        }
        let visible = visible(ctx.world);
        let selected = visible
            .iter()
            .position(|it| ctx.selection.contains(it.entity));
        let found = visible.into_iter().nth(selected.unwrap_or(0));
        Ok(found.map(|seen| (seen.entity, seen.notes)))
    }
}

/// Replaces the lines of notes, such as to erase some of them.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "notes.redraw")]
pub struct RedrawNotes {
    /// The object that has the notes, or the last selected one.
    pub notes: Option<Entity>,
    /// All of its lines, relative to the object. Nothing to erase everything.
    pub strokes: Vec<Stroke>,
}

impl Action for RedrawNotes {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        notes_of(ctx, ctx.object(self.notes)?).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let entity = ctx.object(self.notes)?;
        let notes = Notes {
            strokes: self.strokes,
            ..notes_of(ctx, entity)?
        };
        let command = Quiet::new(SetComponent::new(entity, &notes));
        ctx.commands.run(tr("Change the notes"), command);
        Ok(())
    }
}

/// The notes of an object.
///
/// # Arguments
///
/// * `ctx` - Where to look.
/// * `entity` - The object.
///
/// # Errors
///
/// Fails if it has none.
pub fn notes_of(ctx: &ActionContext, entity: Entity) -> Result<Notes, ActionError> {
    let notes = ctx.world.get::<Notes>(entity).map(|notes| notes.clone());
    notes.ok_or_else(|| ActionError::new(tr("The object has no notes")))
}
