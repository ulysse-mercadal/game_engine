use crate::{Commands, ComponentLook, GameState, Looks, Party, Selection, Workspace, WorldView};
use bevy_reflect::std_traits::ReflectDefault;
use bevy_reflect::{Reflect, ReflectDeserialize, ReflectSerialize};
use engine_api::ecs::{Component, ComponentDescriptor, Entity, Value};
use engine_api::{CommandError, Extensions, ResourceMap, Task, Tasks};
use serde::{Deserialize, Serialize};
use ui_kit::tr;

/// Something that the user can do, and an AI too. The menus, the shortcuts, the panels and the AI
/// all run the same one.
///
/// Its fields are its settings. They are described like those of a component, but it is never put
/// on an entity. An AI finds it from its documentation, and learns to use it from the one of its
/// fields, so both are written for someone who does not see the window.
///
/// An action reads neither the mouse, the keys nor the window: a gesture turns them into
/// settings first. Everything that it asks for is undone as one change.
///
/// ```
/// use bevy_reflect::Reflect;
/// use editor_api::{Action, ActionContext, ActionError};
/// use engine_api::DespawnAll;
/// use engine_api::ecs::{Component, Entity};
///
/// /// Removes objects, with everything below them.
/// #[derive(Component, Reflect, Clone, Debug, Default)]
/// #[component(id = "example.delete")]
/// struct Delete {
///     /// Those that are selected if there is none.
///     objects: Vec<Entity>,
/// }
///
/// impl Action for Delete {
///     fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
///         ctx.objects(&self.objects).map(drop)
///     }
///
///     fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
///         let objects = ctx.objects(&self.objects)?;
///         ctx.commands.run("Delete", DespawnAll(objects));
///         Ok(())
///     }
/// }
/// ```
pub trait Action: Component + Clone {
    /// Tells whether it can be done now with these settings. It is asked at each frame for what is
    /// in a menu, so it must be fast. The limits and the choices of the settings are checked
    /// before.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What the action would work on.
    ///
    /// # Errors
    ///
    /// Fails with what is missing, for the user, such as "Select an object first".
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        _ = ctx;
        Ok(())
    }

    /// Starts to compute in the background what is too slow for a frame, such as an operation on a
    /// large mesh. The editor waits for it before [`run`](Self::run), without stopping the window,
    /// then puts it in the session, where `run` finds it. `None` if nothing is slow, or if `run`
    /// would fail anyway.
    ///
    /// `run` must also work without it: a gesture and a preview do not wait.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What the action would work on. Nothing changes there until `run`.
    fn prepare(&self, ctx: &ActionContext) -> Option<Task<Prepared>> {
        _ = ctx;
        None
    }

    /// Does it, by sending commands.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What to work on.
    ///
    /// # Errors
    ///
    /// Fails with a text for the user. Nothing that it asked for is then done.
    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError>;

    /// What other plugins add to an action that is the same for all of them, such as the
    /// modifiers for the one that adds a modifier. It then has a text `kind`, which gets the id of
    /// one of these, and [`ActionSettings`] named `settings`, which are those of this kind.
    ///
    /// # Arguments
    ///
    /// * `ctx` - Where the extension points are.
    fn kinds(ctx: &ActionContext) -> Vec<ActionKind> {
        _ = ctx;
        Vec::new()
    }
}

/// Puts in the session what [`Action::prepare`] computed.
pub type Prepared = Box<dyn FnOnce(&mut ResourceMap) + Send>;

/// What an [`Action`] works on.
pub struct ActionContext<'a> {
    pub world: WorldView<'a>,
    pub commands: &'a mut Commands,
    pub selection: &'a mut Selection,
    /// See [`PanelContext::extensions`](crate::PanelContext::extensions).
    pub extensions: &'a Extensions,
    /// See [`PanelContext::session`](crate::PanelContext::session). What changes there does not
    /// come back when the action is undone.
    pub session: &'a mut ResourceMap,
    /// The current one.
    pub workspace: &'a Workspace,
    /// What the game does. Some changes would not be undone when it stops.
    pub game: GameState,
    /// Where [`Action::prepare`] computes. A game does not wait for it, unlike for the ones of the
    /// world.
    pub tasks: &'a Tasks,
    /// Games that run next to the scene. What an action asks for there is done once its commands
    /// are, and is not undone.
    pub party: Party<'a>,
    /// How components are shown, with the names that the user knows.
    pub looks: &'a Looks,
    /// What an action that measures or looks for something found, for whoever asked. `Null` for
    /// the others.
    pub answer: Value,
}

impl ActionContext<'_> {
    /// For an action that changes files, such as meshes and materials, or anything else that would
    /// not come back when the game stops.
    ///
    /// # Errors
    ///
    /// Fails while a game runs.
    pub fn check_stopped(&self) -> Result<(), ActionError> {
        match self.game {
            GameState::Stopped => Ok(()),
            _ => Err(ActionError::new(tr("Stop the game to change it."))),
        }
    }

    /// The objects that an action is for: those that it was given, or the selected ones.
    ///
    /// # Arguments
    ///
    /// * `given` - The ones of its settings.
    ///
    /// # Errors
    ///
    /// Fails if nothing is given nor selected, or if one of them is gone.
    pub fn objects(&self, given: &[Entity]) -> Result<Vec<Entity>, ActionError> {
        let objects = match given {
            [] => self.selection.entities(),
            given => given,
        };
        if objects.is_empty() {
            return Err(ActionError::new(tr("Select an object first")));
        }
        if !objects.iter().all(|object| self.world.is_alive(*object)) {
            return Err(ActionError::new(tr("The object is not there anymore")));
        }
        Ok(objects.to_vec())
    }

    /// The same for an action on a single object: the last selected one if none is given.
    ///
    /// # Arguments
    ///
    /// * `given` - The one of its settings.
    ///
    /// # Errors
    ///
    /// Fails if nothing is given nor selected, or if it is gone.
    pub fn object(&self, given: Option<Entity>) -> Result<Entity, ActionError> {
        let given = given.or(self.selection.main());
        let objects = self.objects(given.as_slice())?;
        Ok(objects[0])
    }
}

/// Why an action cannot be done, for the user.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct ActionError(String);

impl ActionError {
    /// An error with a message.
    ///
    /// # Arguments
    ///
    /// * `message` - What the user reads, already translated.
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl From<CommandError> for ActionError {
    fn from(error: CommandError) -> Self {
        Self(tr(&error.to_string()).to_owned())
    }
}

/// One of the things that an action can work with, see [`Action::kinds`].
#[derive(Clone)]
pub struct ActionKind {
    /// What the user reads.
    pub label: &'static str,
    /// Its settings, with the id that `kind` gets. The documentation of their type is what an AI
    /// reads.
    pub settings: ComponentDescriptor,
    /// The units, the limits and the choices of its settings.
    pub look: Option<ComponentLook>,
}

/// Settings whose type depends on the [kind](Action::kinds) of the action. Those that are missing
/// are for the action to complete.
#[derive(Reflect, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[reflect(opaque, Serialize, Deserialize, Default)]
pub struct ActionSettings(pub Value);
