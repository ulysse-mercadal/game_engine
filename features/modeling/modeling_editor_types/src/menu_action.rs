use crate::{OperationMenu, RightClick};
use editor_api::egui::KeyboardShortcut;
use editor_api::ui_kit::Icon;
use editor_api::{Action, ActionRequest};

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
    /// `None` for one that is only in the menu of the right button of the mouse.
    pub menu: Option<&'static OperationMenu>,
    /// Where it is in its menu, see [`OperationMenu::order`].
    pub order: i32,
    /// Where it is in the menu of the right button of the mouse. `None` if it is not there.
    pub right_click: Option<RightClick>,
    /// While the mouse is over the view.
    pub shortcuts: Vec<KeyboardShortcut>,
    /// `None` for both.
    pub work_on: Option<WorkOn>,
    /// What it runs.
    pub request: ActionRequest,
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
            menu: Some(menu),
            ..Self::out_of_menus(label, action)
        }
    }

    /// The same, in no menu at first.
    ///
    /// # Arguments
    ///
    /// * `label` - What the user reads, in English.
    /// * `action` - What it runs, with its settings.
    pub fn out_of_menus(label: &'static str, action: impl Action) -> Self {
        Self {
            label,
            icon: None,
            menu: None,
            order: 0,
            right_click: None,
            shortcuts: Vec::new(),
            work_on: None,
            request: ActionRequest::new(&action, None),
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

    /// Puts it somewhere in its menu.
    ///
    /// # Arguments
    ///
    /// * `order` - See [`OperationMenu::order`].
    #[must_use]
    pub fn at(mut self, order: i32) -> Self {
        self.order = order;
        self
    }

    /// Also puts it in the menu of the right button of the mouse.
    ///
    /// # Arguments
    ///
    /// * `place` - Where it is there.
    #[must_use]
    pub fn at_right_click(mut self, place: RightClick) -> Self {
        self.right_click = Some(place);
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
}
