use crate::OperationMenu;
use editor_api::egui::KeyboardShortcut;
use editor_api::ui_kit::Icon;
use editor_api::{Action, Commands};
use std::sync::Arc;

engine_api::extension_point! {
    /// Lines that run an action, next to the operations in the menus of the workspace.
    pub MenuActions("modeling.menu_actions"): MenuAction
}

/// What the user changes in the workspace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkOn {
    /// Whole objects.
    Objects,
    /// The vertices, the edges and the faces of a mesh.
    Mesh,
}

/// A line of a menu of the workspace that runs an [`Action`].
///
/// ```
/// # use bevy_reflect::Reflect;
/// # use editor_api::{Action, ActionContext, ActionError};
/// # use engine_api::ecs::Component;
/// # use modeling_editor_types::{MenuAction, WorkOn, menus};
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
/// MenuAction::new("Grow by a meter", &menus::ALIGN, Grow { size: 1.0 }).only_on(WorkOn::Objects);
/// ```
#[derive(Clone)]
pub struct MenuAction {
    /// What the user reads.
    pub label: &'static str,
    pub icon: Option<Icon>,
    pub menu: &'static OperationMenu,
    /// While the mouse is over the view.
    pub shortcuts: Vec<KeyboardShortcut>,
    /// `None` for both.
    pub work_on: Option<WorkOn>,
    run: Arc<dyn Fn(&mut Commands) + Send + Sync>,
}

impl MenuAction {
    /// A line without icon nor shortcut.
    ///
    /// # Arguments
    ///
    /// * `label` - What the user reads, in English.
    /// * `menu` - The menu that has it.
    /// * `action` - What it runs, with its settings.
    pub fn new(label: &'static str, menu: &'static OperationMenu, action: impl Action) -> Self {
        Self {
            label,
            icon: None,
            menu,
            shortcuts: Vec::new(),
            work_on: None,
            run: Arc::new(move |commands| commands.act(&action)),
        }
    }

    /// Shows an icon before the label.
    ///
    /// # Arguments
    ///
    /// * `icon` - The icon.
    #[must_use]
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Also runs it with keys.
    ///
    /// # Arguments
    ///
    /// * `shortcut` - The keys.
    #[must_use]
    pub fn shortcut(mut self, shortcut: KeyboardShortcut) -> Self {
        self.shortcuts.push(shortcut);
        self
    }

    /// Only shows it while the user changes this.
    ///
    /// # Arguments
    ///
    /// * `work_on` - What the user changes.
    #[must_use]
    pub fn only_on(mut self, work_on: WorkOn) -> Self {
        self.work_on = Some(work_on);
        self
    }

    /// Asks for the action.
    ///
    /// # Arguments
    ///
    /// * `commands` - What runs it.
    pub fn run(&self, commands: &mut Commands) {
        (self.run)(commands);
    }
}
