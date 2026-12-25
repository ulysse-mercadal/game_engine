use crate::check::{check_values, missing_field};
use crate::{
    Action, ActionContext, ActionEntry, ActionError, ActionKind, ActionLine, ActionLook,
    ComponentLook, Prepared,
};
use engine_api::Task;
use engine_api::ecs::{ComponentDescriptor, Value, component_from};
use ui_kit::tr_with;

/// In the error for an item of a list without all of its fields.
const NOT_WHOLE: &str = "to push invalid value";

/// Any [`Action`] with its look, without knowing its type. For the editor.
pub trait RegisteredAction: Send + Sync {
    /// What the user reads.
    fn label(&self) -> &'static str;

    /// With its id, the types of its settings and their documentation.
    fn descriptor(&self) -> ComponentDescriptor;

    /// The units and the limits of its settings.
    fn look(&self) -> &ComponentLook;

    /// The lines of the menu.
    fn lines(&self) -> Vec<&ActionLine>;

    /// See [`Action::kinds`].
    ///
    /// # Arguments
    ///
    /// * `ctx` - Where the extension points are.
    fn kinds(&self, ctx: &ActionContext) -> Vec<ActionKind>;

    /// See [`Action::check`].
    ///
    /// # Arguments
    ///
    /// * `settings` - Those to do it with.
    /// * `ctx` - What it would work on.
    ///
    /// # Errors
    ///
    /// Fails if the settings are wrong, or if it cannot be done now.
    fn check(&self, settings: &ActionInput, ctx: &ActionContext) -> Result<(), ActionError>;

    /// See [`Action::prepare`]. `None` as well if it cannot be done.
    ///
    /// # Arguments
    ///
    /// * `settings` - Those to do it with.
    /// * `ctx` - What it would work on.
    fn prepare(&self, settings: &ActionInput, ctx: &ActionContext) -> Option<Task<Prepared>>;

    /// See [`Action::run`].
    ///
    /// # Arguments
    ///
    /// * `settings` - Those to do it with.
    /// * `ctx` - What to work on.
    ///
    /// # Errors
    ///
    /// Fails if the settings are wrong, or if it cannot be done.
    fn run(&self, settings: &ActionInput, ctx: &mut ActionContext) -> Result<(), ActionError>;
}

/// Where the settings of an action come from.
#[derive(Clone, Debug, PartialEq)]
pub enum ActionInput {
    /// The line of the menu with this number.
    Line(usize),
    /// Those that are missing get their default value.
    Settings(Value),
}

impl<A: Action> ActionLook<A> {
    /// The action with these settings.
    ///
    /// # Arguments
    ///
    /// * `input` - Where they are.
    /// * `ctx` - What it would work on.
    ///
    /// # Errors
    ///
    /// Fails if they are not those of this action.
    fn action(&self, input: &ActionInput, ctx: &ActionContext) -> Result<A, ActionError> {
        match input {
            ActionInput::Line(index) => {
                let entry = self.entries.get(*index);
                let entry = entry.ok_or_else(|| ActionError::new("there is no such line"));
                entry.map(|entry: &ActionEntry<A>| entry.action.clone())
            }
            ActionInput::Settings(value) => {
                let action = component_from::<A>(value.clone()).map_err(|error| {
                    let missing = error.contains(NOT_WHOLE).then_some(A::type_info());
                    let missing = missing.and_then(|info| missing_field(info, value, ""));
                    ActionError::new(missing.unwrap_or(error))
                })?;
                let looks = &self.settings.fields;
                check_values(ctx.world, A::type_info(), value, looks).map_err(ActionError::new)?;
                check_kind::<A>(value, ctx)?;
                Ok(action)
            }
        }
    }
}

/// Refuses a kind that no plugin brings, and settings that it cannot have.
///
/// # Arguments
///
/// * `value` - The settings of the action, with those of the kind inside.
/// * `ctx` - Where the kinds come from.
///
/// # Errors
///
/// Fails with what is wrong.
fn check_kind<A: Action>(value: &Value, ctx: &ActionContext) -> Result<(), ActionError> {
    let Some(id) = value["kind"].as_str() else {
        return Ok(());
    };
    let kinds = A::kinds(ctx);
    if kinds.is_empty() {
        return Ok(());
    }
    let Some(kind) = kinds.iter().find(|kind| kind.settings.id == id) else {
        let text = tr_with("There is no kind `{kind}`", &[("kind", &id)]);
        return Err(ActionError::new(text));
    };
    let looks = kind.look.as_ref().map_or(&[][..], |look| &look.fields);
    let info = (kind.settings.type_info)();
    check_values(ctx.world, info, &value["settings"], looks).map_err(ActionError::new)
}

impl<A: Action> RegisteredAction for ActionLook<A> {
    fn label(&self) -> &'static str {
        self.label
    }

    fn descriptor(&self) -> ComponentDescriptor {
        ComponentDescriptor::of::<A>()
    }

    fn look(&self) -> &ComponentLook {
        &self.settings
    }

    fn lines(&self) -> Vec<&ActionLine> {
        self.entries.iter().map(|entry| &entry.line).collect()
    }

    fn kinds(&self, ctx: &ActionContext) -> Vec<ActionKind> {
        A::kinds(ctx)
    }

    fn check(&self, settings: &ActionInput, ctx: &ActionContext) -> Result<(), ActionError> {
        self.action(settings, ctx)?.check(ctx)
    }

    fn prepare(&self, settings: &ActionInput, ctx: &ActionContext) -> Option<Task<Prepared>> {
        let action = self.action(settings, ctx).ok()?;
        let prepared = action.prepare(ctx)?;
        action.check(ctx).ok()?;
        Some(prepared)
    }

    fn run(&self, settings: &ActionInput, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let action = self.action(settings, ctx)?;
        action.check(ctx)?;
        action.run(ctx)
    }
}
