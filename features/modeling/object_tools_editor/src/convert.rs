use crate::targets::with_mesh;
use crate::{line, provide};
use bevy_reflect::Reflect;
use editor_api::ui_kit::tr;
use editor_api::{Action, ActionContext, ActionError, ActionLook, EditorRegistrar};
use engine_api::ecs::{Component, Entity};
use engine_api::{CommandError, DespawnAll, Extensions};
use modeling_editor_types::{InSteps, RightClick, Steps, menus};
use modeling_types::{ModifierStep, modifiers_of};

/// Adds the tool.
///
/// # Arguments
///
/// * `registrar` - The one of the plugin.
pub fn register(registrar: &mut EditorRegistrar) {
    const LABEL: &str = "Convert to a mesh";
    registrar.action(ActionLook::<ConvertToMesh>::new(LABEL));
    let line = line(LABEL, &menus::OBJECT, ConvertToMesh::default());
    let line = line.at(50).at_right_click(RightClick::new(33));
    provide(registrar, [line]);
}

/// Puts what the modifiers of objects do in their mesh, and removes the modifiers. A mesh that comes
/// from a file can be changed from then on. A modifier that shows an error does nothing.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "mesh.convert")]
pub struct ConvertToMesh {
    /// Those to convert, or the selected ones if there is none.
    pub objects: Vec<Entity>,
}

impl Action for ConvertToMesh {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        ctx.check_stopped()?;
        with_mesh(ctx, &self.objects).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        self.check(ctx)?;
        let objects = ctx.objects(&self.objects)?;
        let changed = with_mesh(ctx, &self.objects)?;
        let change = move |steps: &mut Steps| {
            let mut objects = changed.into_iter();
            objects.try_for_each(|object| convert(steps, object))
        };
        let change = InSteps { objects, change };
        ctx.commands.run(tr("Convert to a mesh"), change);
        Ok(())
    }
}

/// Applies all the modifiers of an object. Those that are off or that fail do nothing, as in the
/// view.
///
/// # Arguments
///
/// * `steps` - What makes the changes.
/// * `object` - The object. It gets its own mesh.
fn convert(steps: &mut Steps, object: Entity) -> Result<(), CommandError> {
    let modifiers = modifiers_of(steps.world, object);
    if modifiers.is_empty() {
        return steps.mesh(object).map(drop);
    }
    let stored = steps.own_mesh(object)?;
    let mut mesh = stored.mesh.without_relief();
    let extensions = steps.world.resource::<Extensions>();
    let extensions = extensions.ok_or_else(|| CommandError::new("there are no plugins"))?;
    for modifier in &modifiers {
        let step = ModifierStep::read(steps.world, &extensions, object, *modifier);
        if let Some(step) = step {
            mesh = step.apply(&mesh, &stored.mesh).unwrap_or(mesh);
        }
    }
    drop(extensions);
    steps.replace(&stored.path, mesh)?;
    steps.run(DespawnAll(modifiers)).map(drop)
}
