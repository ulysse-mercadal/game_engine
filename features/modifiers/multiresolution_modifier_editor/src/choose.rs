use crate::levelled::{Chosen, Levelled};
use bevy_reflect::Reflect;
use editor_api::ui_kit::tr;
use editor_api::{Action, ActionContext, ActionError};
use engine_api::ecs::{Component, Entity};
use mesh_levels_types::with_level_count;

/// Chooses the levels of details to show and to sculpt. Those that the mesh does not have yet are added, and are then shown
/// too.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[component(id = "mesh.choose_levels")]
pub struct ChooseLevels {
    /// What has the mesh, or the last selected object.
    pub object: Option<Entity>,
    /// The level to show, 0 for the mesh itself. It stays the same without it.
    pub shown: Option<u32>,
    /// The level to sculpt, 0 for the mesh itself. It stays the same without it.
    pub sculpted: Option<u32>,
}

impl ChooseLevels {
    /// The levels of the object, with how many it has then.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What runs the action.
    ///
    /// # Errors
    ///
    /// Fails if there is no mesh, or if it cannot have so many levels.
    fn levels(&self, ctx: &ActionContext) -> Result<(Levelled, u32), ActionError> {
        let levels = Levelled::of(ctx, self.object)?;
        let wanted = self.shown.max(self.sculpted).unwrap_or_default();
        let count = levels.count().max(wanted);
        match count == levels.count() || levels.can_have(count) {
            true => Ok((levels, count)),
            false => Err(ActionError::new(tr("The mesh cannot have so many levels"))),
        }
    }
}

impl Action for ChooseLevels {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        self.levels(ctx).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let (levels, count) = self.levels(ctx)?;
        let is_deeper = count > levels.count();
        let mesh = is_deeper.then(|| with_level_count(&levels.mesh, count));
        let shown = if is_deeper {
            count
        } else {
            levels.chosen.shown
        };
        let chosen = Chosen {
            shown: self.shown.unwrap_or(shown),
            sculpted: self.sculpted.unwrap_or(levels.chosen.sculpted),
        };
        levels.change(ctx, "Go to a level", mesh, chosen)
    }
}
