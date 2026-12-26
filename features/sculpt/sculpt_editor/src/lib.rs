//! The workspace where the user sculpts a mesh.

mod actions;
mod brush_panel;
mod brushes_panel;
mod cursor;
mod hand;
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
use paint_editor_types::Falloffs;
use scene_editor_types::ViewTools;
use sculpt_editor_types::SculptBrushes;
use tool::SculptTool;

/// Id of the workspace.
const WORKSPACE: &str = "sculpt";
/// Id of the panel with all the brushes.
const BRUSHES: &str = "sculpt.brushes";
/// Id of the panel with the settings of the current brush.
const BRUSH: &str = "sculpt.brush";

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
        registrar.extension_point::<Falloffs>();
        registrar.workspace(
            Workspace::new(WORKSPACE, "Sculpture", Icon::Bump)
                .order(15)
                .panel(BRUSHES, Place::Left)
                .panel("scene.hierarchy", Place::Left)
                .panel("scene.viewport", Place::Center)
                .panel(BRUSH, Place::Right)
                .with_own_tools(),
        );
        registrar.workspace_panel(BRUSHES, BrushesPanel::default());
        registrar.workspace_panel(BRUSH, BrushPanel);
        registrar.provide::<ViewTools>(Box::new(SculptTool));
        actions::register(registrar);
    }
}
