use crate::{Action, ComponentLook, FieldLook};
use egui::KeyboardShortcut;
use ui_kit::Icon;

/// How the user reaches an [`Action`], and what its settings mean.
///
/// ```
/// # use bevy_reflect::Reflect;
/// # use editor_api::{Action, ActionContext, ActionEntry, ActionError, ActionLook, FieldLook};
/// # use engine_api::ecs::Component;
/// # /// Grows.
/// # #[derive(Component, Reflect, Clone, Debug, Default)]
/// # #[component(id = "example.grow")]
/// # struct Grow {
/// #     size: f32,
/// # }
/// # impl Action for Grow {
/// #     fn run(self, _: &mut ActionContext) -> Result<(), ActionError> {
/// #         Ok(())
/// #     }
/// # }
/// ActionLook::<Grow>::new("Grow")
///     .field(FieldLook::new("size", "Size").unit("m"))
///     .entry(ActionEntry::new("Grow by a meter", Grow { size: 1.0 }));
/// ```
#[derive(Clone, Debug)]
pub struct ActionLook<A> {
    /// What the user reads.
    pub label: &'static str,
    /// Its id, and the units and limits of its settings.
    pub settings: ComponentLook,
    pub entries: Vec<ActionEntry<A>>,
}

/// A line of the menu "Scene" that runs an action. One action can have several, with other
/// settings.
#[derive(Clone, Debug)]
pub struct ActionEntry<A> {
    pub line: ActionLine,
    /// With its settings.
    pub action: A,
}

/// What the menu shows for an [`ActionEntry`].
#[derive(Clone, Debug)]
pub struct ActionLine {
    /// What the user reads.
    pub label: &'static str,
    pub icon: Option<Icon>,
    /// Ignored while the user writes. One that is for the current workspace comes before the
    /// others.
    pub shortcut: Option<KeyboardShortcut>,
    /// The only one where it is, by id. `None` for all those that do not have
    /// [their own tools](crate::Workspace::with_own_tools).
    pub workspace: Option<&'static str>,
}

impl<A: Action> ActionLook<A> {
    /// An action that is in no menu.
    ///
    /// # Arguments
    ///
    /// * `label` - What the user reads.
    pub fn new(label: &'static str) -> Self {
        Self {
            label,
            settings: ComponentLook::new(A::ID, Icon::Group),
            entries: Vec::new(),
        }
    }

    /// Tells what one of its settings means.
    ///
    /// # Arguments
    ///
    /// * `field` - Its label, its unit, its limits.
    #[must_use]
    pub fn field(mut self, field: FieldLook) -> Self {
        self.settings = self.settings.field(field);
        self
    }

    /// Adds a line to the menu.
    ///
    /// # Arguments
    ///
    /// * `entry` - The line, below those that are already there.
    #[must_use]
    pub fn entry(mut self, entry: ActionEntry<A>) -> Self {
        self.entries.push(entry);
        self
    }
}

impl<A: Action> ActionEntry<A> {
    /// A line without icon nor shortcut.
    ///
    /// # Arguments
    ///
    /// * `label` - What the user reads.
    /// * `action` - What it runs, with its settings.
    pub fn new(label: &'static str, action: A) -> Self {
        let line = ActionLine {
            label,
            icon: None,
            shortcut: None,
            workspace: None,
        };
        Self { line, action }
    }

    /// Shows an icon before the label.
    ///
    /// # Arguments
    ///
    /// * `icon` - The icon.
    #[must_use]
    pub fn icon(mut self, icon: Icon) -> Self {
        self.line.icon = Some(icon);
        self
    }

    /// Also runs it with a key.
    ///
    /// # Arguments
    ///
    /// * `shortcut` - The key, see [`ActionLine::shortcut`].
    #[must_use]
    pub fn shortcut(mut self, shortcut: KeyboardShortcut) -> Self {
        self.line.shortcut = Some(shortcut);
        self
    }

    /// Only shows it in one workspace. An AI can still use the action everywhere.
    ///
    /// # Arguments
    ///
    /// * `workspace` - Its id.
    #[must_use]
    pub fn only_in(mut self, workspace: &'static str) -> Self {
        self.line.workspace = Some(workspace);
        self
    }
}
