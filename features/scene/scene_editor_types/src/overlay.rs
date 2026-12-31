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
    pub usage: ViewModeUse,
    pub icon: Icon,
    /// Whether transparent objects are drawn as if they hid what is behind them.
    pub is_opaque: bool,
    pub pipeline: Arc<Pipeline>,
}

/// When the user needs a way to draw the scene. Those for the same use are together in the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewModeUse {
    /// To make and place things.
    Work,
    /// To look for what is wrong in one property of the surfaces.
    Check,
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
    /// Whether it is there until the user hides it.
    pub is_shown_at_first: bool,
    /// See [`Pipeline::add_overlay`].
    pub pipeline: Arc<Pipeline>,
}
