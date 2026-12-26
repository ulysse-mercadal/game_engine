use crate::marks::visible;
use bevy_reflect::Reflect;
use editor_api::ui_kit::tr;
use editor_api::{Action, ActionContext, ActionError, ActionSettings, Prepared};
use engine_api::Task;
use engine_api::ecs::{Component, Entity};
use modeling_editor_types::Operate;
use notes_types::Stroke;
use scene_types::GlobalTransform;
use serde_json::json;

/// Puts each selected line of edges of a mesh on the closest line of the notes. How vertices are
/// spread can be changed afterwards, as this is the operation `mesh.follow_lines`.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "notes.follow")]
pub struct FollowNotes {
    /// What has the mesh, or the last selected object. It needs a mesh that can be edited.
    pub object: Option<Entity>,
    /// The object that has the notes, or none to look at all the visible ones.
    pub notes: Option<Entity>,
}

impl Action for FollowNotes {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        self.operate(ctx)?.check(ctx)
    }

    fn prepare(&self, ctx: &ActionContext) -> Option<Task<Prepared>> {
        self.operate(ctx).ok()?.prepare(ctx)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        self.operate(ctx)?.run(ctx)
    }
}

impl FollowNotes {
    /// What changes the mesh, with the lines of the notes.
    ///
    /// # Arguments
    ///
    /// * `ctx` - Where the notes and the mesh are.
    ///
    /// # Errors
    ///
    /// Fails if there is no line, or no object.
    fn operate(&self, ctx: &ActionContext) -> Result<Operate, ActionError> {
        let object = ctx.object(self.object)?;
        let place = ctx.world.get::<GlobalTransform>(object);
        let to_mesh = place
            .map(|place| place.affine.inverse())
            .unwrap_or_default();
        let is_meant = |entity| self.notes.is_none_or(|notes| notes == entity);
        let lines = visible(ctx.world, |seen| {
            let to_mesh = to_mesh * seen.place;
            let line = |stroke: &Stroke| {
                let points = stroke.points.iter();
                let points: Vec<_> = points.map(|it| to_mesh.transform_point3(*it)).collect();
                json!({ "points": points })
            };
            let strokes = seen.notes.strokes.iter();
            let strokes = strokes.filter(|_| is_meant(seen.entity));
            strokes.map(line).collect::<Vec<_>>()
        });
        let lines = lines.concat();
        if lines.is_empty() {
            return Err(ActionError::new(tr("Draw a note first")));
        }
        Ok(Operate {
            object: Some(object),
            kind: "mesh.follow_lines".to_owned(),
            settings: ActionSettings(json!({ "lines": lines })),
            ..Operate::default()
        })
    }
}
