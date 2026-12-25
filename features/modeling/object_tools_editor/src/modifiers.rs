use crate::steps::{InSteps, Steps};
use crate::{line, provide};
use bevy_reflect::Reflect;
use editor_api::ui_kit::tr;
use editor_api::{Action, ActionContext, ActionError, ActionLook, EditorRegistrar};
use engine_api::ecs::{ChildOf, Component, Entity};
use engine_api::{CommandError, DespawnAll, Duplicate, SetComponent};
use modeling_editor_types::menus;
use modeling_types::modifiers_of;

/// Adds the tool.
///
/// # Arguments
///
/// * `registrar` - The one of the plugin.
pub fn register(registrar: &mut EditorRegistrar) {
    const LABEL: &str = "Copy the modifiers";
    registrar.action(ActionLook::<CopyModifiers>::new(LABEL));
    let line = line(LABEL, &menus::OBJECT, CopyModifiers::default());
    provide(registrar, [line]);
}

/// Gives objects the same modifiers as the last one, instead of those that they had.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "modifier.copy")]
pub struct CopyModifiers {
    /// Those to change, or the selected ones if there is none. The last one has the modifiers.
    pub objects: Vec<Entity>,
}

impl Action for CopyModifiers {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        ctx.check_stopped()?;
        match ctx.objects(&self.objects)?.len() {
            1 => Err(ActionError::new(tr("Select several objects first"))),
            _ => Ok(()),
        }
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        self.check(ctx)?;
        let objects = ctx.objects(&self.objects)?;
        let changed = objects.clone();
        let change = move |steps: &mut Steps| copy(steps, &changed);
        let change = InSteps { objects, change };
        ctx.commands.run(tr("Copy the modifiers"), change);
        Ok(())
    }
}

/// Copies the modifiers of the last object to the others.
///
/// # Arguments
///
/// * `steps` - What makes the changes.
/// * `objects` - The objects.
fn copy(steps: &mut Steps, objects: &[Entity]) -> Result<(), CommandError> {
    let Some((last, others)) = objects.split_last() else {
        return Ok(());
    };
    let modifiers = modifiers_of(steps.world, *last);
    for object in others.iter().filter(|object| *object != last) {
        steps.mesh(*object)?;
        steps.run(DespawnAll(modifiers_of(steps.world, *object)))?;
        for copy in steps.run(Duplicate(modifiers.clone()))? {
            steps.run(SetComponent::new(copy, &ChildOf(*object)))?;
        }
    }
    Ok(())
}
