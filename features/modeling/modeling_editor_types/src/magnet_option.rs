use editor_api::ActionContext;
use editor_api::egui::Ui;

engine_api::extension_point! {
    /// Lines at the end of the window of the magnet, while it is on.
    pub MagnetOptions("modeling.magnet_options"): dyn MagnetOption
}

/// Something else that happens once what the user moves sticks to something.
pub trait MagnetOption: Send + Sync {
    /// Draws the line.
    ///
    /// # Arguments
    ///
    /// * `ui` - The window.
    /// * `ctx` - What the line can read and change.
    fn ui(&self, ui: &mut Ui, ctx: &mut ActionContext);
}
