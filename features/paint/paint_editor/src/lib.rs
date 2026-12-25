//! Paints the textures of the objects in the view of the scene, or flat.

mod actions;
mod brush_panel;
mod hand;
mod image_panel;
mod settings;
mod surface;
mod target;
mod tool;
mod toolbar;
mod uv_lines;

use brush_panel::BrushPanel;
use editor_api::ui_kit::{Icon, Language};
use editor_api::{
    EditorPlugin, EditorRegistrar, Place, ToolbarParts, Workspace, export_editor_plugin,
};
use engine_api::Manifest;
use image_panel::ImagePanel;
use material_editor_types::MaterialSlots;
use paint_editor_types::{BlendModes, Brushes, Falloffs};
use scene_editor_types::ViewTools;
use tool::PaintTool;
use toolbar::BrushButtons;

/// Id of the workspace.
const WORKSPACE: &str = "paint.texture";

#[derive(Default)]
struct PaintEditor;

export_editor_plugin!(PaintEditor);

impl EditorPlugin for PaintEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("paint_editor", env!("CARGO_PKG_VERSION"))
            .depends_on("scene")
            .depends_on("material")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.texts(Language::French, include_str!("../texts/fr.json"));
        actions::register(registrar);
        registrar.extension_point::<Brushes>();
        registrar.extension_point::<BlendModes>();
        registrar.extension_point::<Falloffs>();
        registrar.extension_point::<MaterialSlots>();
        registrar.workspace(
            Workspace::new(WORKSPACE, "Texture", Icon::Texture)
                .order(20)
                .panel("scene.viewport", Place::Center)
                .split_panel("paint.image", Place::Left, 0.35)
                .panel("paint.brush", Place::Right)
                .panel("material.material", Place::Right)
                .panel("scene.hierarchy", Place::Right)
                .with_own_tools(),
        );
        registrar.workspace_panel("paint.image", ImagePanel::default());
        registrar.workspace_panel("paint.brush", BrushPanel);
        registrar.provide::<ViewTools>(Box::new(PaintTool));
        registrar.provide::<ToolbarParts>(Box::new(BrushButtons));
    }
}
