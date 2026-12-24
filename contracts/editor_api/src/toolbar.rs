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

    /// Called at each frame. Controls follow each other from left to right. What the user
    /// chooses there is usually kept in [`ActionContext::session`].
    fn ui(&self, ui: &mut Ui, ctx: &mut ActionContext);
}
