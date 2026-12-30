use crate::ActionContext;
use egui::Ui;

engine_api::extension_point! {
    /// What plugins add to the bar at the top of the window, from the left.
    pub ToolbarParts("editor.toolbar"): dyn ToolbarPart
}

/// Buttons that go together, such as "the tools of the view".
pub trait ToolbarPart: Send + Sync {
    /// The one with the smallest number comes first.
    fn order(&self) -> i32;

    /// The only [`Workspace`](crate::Workspace) where it is, by id. `None` for all those
    /// that do not have [their own tools](crate::Workspace::with_own_tools).
    fn workspace(&self) -> Option<&str> {
        None
    }

    /// Whether it goes with the part before it, without a line between them.
    fn follows_others(&self) -> bool {
        false
    }

    /// Draws the controls. Called at each frame. They follow each other from left to
    /// right. What the user chooses there is usually kept in
    /// [`ActionContext::session`].
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw.
    /// * `ctx` - What the controls can read and change.
    fn ui(&self, ui: &mut Ui, ctx: &mut ActionContext);
}
