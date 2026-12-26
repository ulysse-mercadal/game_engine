use editor_api::PanelContext;
use editor_api::egui::Ui;

engine_api::extension_point! {
    /// Boxes in the bottom right corner of the view, from top to bottom. They are only there while no game runs.
    pub ViewBoxes("scene.view_boxes"): dyn ViewBox
}

/// A box over a corner of the view, for what the user has to see where they look, such as the settings of what
/// they just did.
pub trait ViewBox: Send + Sync {
    /// The only [`Workspace`](editor_api::Workspace) that has it, by id, with those that
    /// [have its tools](editor_api::Workspace::with_tools_of). `None` for all of them.
    fn workspace(&self) -> Option<&str> {
        None
    }

    /// Whether there is something to show now.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What the box can read.
    fn is_shown(&self, ctx: &PanelContext) -> bool;

    /// Draws it, at each frame where it is shown.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw. What is too high scrolls.
    /// * `ctx` - What the box can read and change.
    fn ui(&self, ui: &mut Ui, ctx: &mut PanelContext);
}
