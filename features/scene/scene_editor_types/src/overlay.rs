use editor_api::egui::Key;
use editor_api::ui_kit::Icon;
use render_api::Pipeline;
use std::sync::Arc;

engine_api::extension_point! {
    /// Other ways to draw the scene, listed in the view.
    pub ViewModes("scene.view_modes"): ViewMode
}

/// A way to draw the scene, such as "only the normals".
pub struct ViewMode {
    /// What the user reads.
    pub label: &'static str,
    /// Selects it while the mouse is over the view.
    pub key: Option<Key>,
    pub pipeline: Arc<Pipeline>,
}

engine_api::extension_point! {
    /// What is drawn over the scene in the editor.
    pub ViewOverlays("scene.view_overlays"): ViewOverlay
}

/// Something that passes draw over the scene, such as a grid. The user can hide it.
///
/// Its extractors find in the settings of the view which objects are selected, see
/// `scene_render_types::Highlight`.
pub struct ViewOverlay {
    /// What the user reads. Those with the same label are shown and hidden together.
    pub label: &'static str,
    pub icon: Icon,
    /// See [`Pipeline::add_overlay`].
    pub pipeline: Arc<Pipeline>,
}
