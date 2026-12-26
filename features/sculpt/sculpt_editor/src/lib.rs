//! The workspace where the user sculpts a mesh.

mod actions;
mod brush_panel;
mod brushes_panel;
mod change_mask;
mod cursor;
mod hand;
mod mask_menu;
mod plane;
mod sculptor;
mod settings;
mod size;
mod stroke_panel;
mod symmetry_panel;
mod target;
mod texture;
mod texture_panel;
mod tool;
mod trail;

use brush_panel::BrushPanel;
use brushes_panel::BrushesPanel;
use editor_api::ui_kit::{Icon, Language};
use editor_api::{EditorPlugin, EditorRegistrar, Place, Workspace, export_editor_plugin};
use engine_api::Manifest;
use mask_menu::{MaskButton, MaskPanel};
use paint_editor_types::Falloffs;
use render_api::Pipeline;
use scene_editor_types::{ViewButtons, ViewOverlay, ViewOverlays, ViewTools};
use sculpt_editor_types::{MaskChanges, SculptBrushes};
use std::sync::Arc;
use tool::SculptTool;

/// Id of the workspace.
const WORKSPACE: &str = "sculpt";
/// Id of the panel with all the brushes.
const BRUSHES: &str = "sculpt.brushes";
/// Id of the panel with the settings of the current brush.
const BRUSH: &str = "sculpt.brush";
/// Id of the panel with what changes the mask.
const MASK: &str = "sculpt.mask";

#[derive(Default)]
struct SculptEditor;

export_editor_plugin!(SculptEditor);

impl EditorPlugin for SculptEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("sculpt_editor", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.texts(Language::French, include_str!("../texts/fr.json"));
        registrar.extension_point::<SculptBrushes>();
        registrar.extension_point::<MaskChanges>();
        registrar.extension_point::<Falloffs>();
        registrar.workspace(
            Workspace::new(WORKSPACE, "Sculpture", Icon::Bump)
                .order(15)
                .panel(BRUSHES, Place::Left)
                .panel("scene.hierarchy", Place::Left)
                .panel("scene.viewport", Place::Center)
                .panel(BRUSH, Place::Right)
                .panel(MASK, Place::Right)
                .with_own_tools(),
        );
        registrar.workspace_panel(BRUSHES, BrushesPanel::default());
        registrar.workspace_panel(BRUSH, BrushPanel);
        registrar.workspace_panel(MASK, MaskPanel);
        registrar.provide::<ViewButtons>(Box::new(MaskButton));
        registrar.provide::<ViewOverlays>(Box::new(shown_mask()));
        registrar.provide::<ViewTools>(Box::new(SculptTool));
        actions::register(registrar);
        registrar.action(change_mask::look());
    }
}

/// What is protected, darker on the mesh.
fn shown_mask() -> ViewOverlay {
    let pipeline = Pipeline::from_text(include_str!("mask.json"));
    ViewOverlay {
        label: "Mask",
        is_shown_at_first: true,
        pipeline: Arc::new(pipeline.expect("the file of the plugin is valid")),
    }
}
