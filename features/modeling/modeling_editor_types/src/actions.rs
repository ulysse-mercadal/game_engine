//! What the user and AIs can do to the meshes of objects, for the plugins that need it.

use bevy_reflect::Reflect;
use edit_mesh_types::EditableMesh;
use editor_api::ui_kit::tr;
use editor_api::{Action, ActionContext, ActionError};
use engine_api::Assets;
use engine_api::ecs::{Component, Entity};
use modeling_types::MakeEditable;
use scene_types::{Mesh, MeshInstance};

/// Gives an object its own mesh, that can be changed, instead of the one of a model.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "mesh.make_editable")]
pub struct MakeMeshEditable {
    /// The one to change, or the last selected one.
    pub object: Option<Entity>,
}

impl Action for MakeMeshEditable {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        ctx.check_stopped()?;
        let object = ctx.object(self.object)?;
        if ctx.world.get::<EditableMesh>(object).is_some() {
            return Err(ActionError::new(tr("This mesh can be edited already")));
        }
        let assets = ctx.world.resource::<Assets>();
        let instance = ctx.world.get::<MeshInstance>(object);
        let mesh = assets
            .as_ref()
            .zip(instance)
            .and_then(|(assets, instance)| assets.get::<Mesh>(&instance.mesh).map(drop));
        mesh.ok_or_else(|| ActionError::new(tr("The object has no mesh")))
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        self.check(ctx)?;
        let object = ctx.object(self.object)?;
        ctx.commands
            .run(tr("Make the mesh editable"), MakeEditable(object));
        Ok(())
    }
}
