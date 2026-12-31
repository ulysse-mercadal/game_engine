use crate::ActionContext;
use egui::Ui;

engine_api::extension_point! {
    /// What plugins write in the line at the bottom of the window.
    pub FooterParts("editor.footer"): dyn FooterPart
}

/// What the line at the bottom of the window says in a workspace, such as what the keys do now. A workspace
/// that has none gives the room to its panels.
pub trait FooterPart: Send + Sync {
    /// The only [`Workspace`](crate::Workspace) where it is, by id. `None` for all those
    /// that do not have [their own tools](crate::Workspace::with_own_tools).
    fn workspace(&self) -> Option<&str> {
        None
    }

    /// Draws it. Called at each frame. What is added goes from left to right.
    ///
    /// # Arguments
    ///
    /// * `ui` - The whole line.
    /// * `ctx` - What it can read and change.
    fn ui(&self, ui: &mut Ui, ctx: &mut ActionContext);
}
