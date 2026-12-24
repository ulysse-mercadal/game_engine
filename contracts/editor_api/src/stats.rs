use engine_api::ecs::{ComponentStats, SystemStats};
use render_api::FrameStats;
use std::time::Duration;

engine_api::extension_point! {
    /// What the user reads for the counts of the scene, see [`render_api::SceneCounts`].
    pub CountLabels("editor.count_labels"): CountLabel
}

pub struct CountLabel {
    /// Name of the count: `light.active`.
    pub count: &'static str,
    /// What the user reads.
    pub label: &'static str,
}

/// What the last frame cost.
#[derive(Clone, Debug, Default)]
pub struct Stats {
    /// Time that the last frame took to run the systems.
    pub update: Duration,
    /// To draw the panels.
    pub panels: Duration,
    /// To prepare the images of the scene, without what the graphics card does.
    pub render: Duration,
    pub systems: Vec<SystemStats>,
    pub components: Vec<ComponentStats>,
    /// One for each panel that showed the scene.
    pub views: Vec<ViewStats>,
    /// Memory that the driver gave to the window for its textures and buffers, in bytes. Some
    /// of it may not be on the card. `None` if it is not known.
    pub card_memory: Option<u64>,
}

/// What the graphics card did for a panel.
#[derive(Clone, Debug)]
pub struct ViewStats {
    /// The title of the panel, in English.
    pub title: String,
    pub frame: FrameStats,
}
