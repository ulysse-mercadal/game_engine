//! The workspace where the user paints how much each bone pulls a mesh.

mod actions;
mod brushes;
mod buttons;
mod hand;
mod panel;
mod settings;
mod shown;
mod target;
mod tool;

use buttons::BrushButtons;
use editor_api::ui_kit::Icon;
use editor_api::{EditorRegistrar, Place, ToolbarParts, Workspace};
use paint_editor_types::Falloffs;
use panel::WeightsPanel;
use render_api::Pipeline;
use rig_editor_types::WeightBrushes;
use scene_editor_types::{ViewOverlay, ViewOverlays, ViewTools};
use std::sync::Arc;
use tool::WeightTool;

/// Id of the workspace, and of its panel.
const WORKSPACE: &str = "rig.weights";

/// Adds the workspace with everything in it.
///
/// # Arguments
///
/// * `registrar` - The one of the plugin.
pub fn register(registrar: &mut EditorRegistrar) {
    actions::register(registrar);
    registrar.extension_point::<WeightBrushes>();
    registrar.extension_point::<Falloffs>();
    registrar.workspace(
        Workspace::new(WORKSPACE, "Weights", Icon::Bone)
            .order(25)
            .panel("scene.viewport", Place::Center)
            .panel(WORKSPACE, Place::Right)
            .panel("scene.hierarchy", Place::Right)
            .with_own_tools(),
    );
    registrar.workspace_panel(WORKSPACE, WeightsPanel);
    registrar.provide::<ViewTools>(Box::new(WeightTool));
    registrar.provide::<ToolbarParts>(Box::new(BrushButtons));
    registrar.provide::<ViewOverlays>(Box::new(colors()));
    for brush in brushes::ALL {
        registrar.provide::<WeightBrushes>(Box::new(brush));
    }
}

/// The colors of the weights, over the mesh.
fn colors() -> ViewOverlay {
    let pipeline = Pipeline::from_text(include_str!("weights.json"));
    ViewOverlay {
        label: "Weights",
        is_shown_at_first: true,
        pipeline: Arc::new(pipeline.expect("the file of the plugin is valid")),
    }
}
