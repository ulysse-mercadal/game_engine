//! The workspace where the user sculpts a mesh.

mod actions;
mod area;
mod area_settings;
mod area_view;
mod axes;
mod brush_panel;
mod brushes_panel;
mod change;
mod cloth_panel;
mod colors;
mod command_menu;
mod cursor;
mod detail;
mod filter;
mod filter_settings;
mod filter_view;
mod fine_clay;
mod gesture;
mod guards;
mod hand;
mod pivot;
mod plane;
mod remake;
mod sculptor;
mod settings;
mod size;
mod spread;
mod spread_view;
mod steps;
mod stroke_panel;
mod symmetry_panel;
mod target;
mod texture;
mod texture_panel;
mod tool;
mod toolbar;
mod trail;
mod transform;
mod transform_view;
mod whole;
mod whole_view;

use brush_panel::BrushPanel;
use brushes_panel::BrushesPanel;
use command_menu::{CommandMenus, CommandPanel};
use editor_api::ui_kit::{Icon, Language};
use editor_api::{
    EditorPlugin, EditorRegistrar, Place, ToolbarParts, Workspace, export_editor_plugin,
};
use engine_api::Manifest;
use paint_editor_types::Falloffs;
use remake::RemakePanel;
use render_api::Pipeline;
use scene_editor_types::{ViewButtons, ViewOverlay, ViewOverlays, ViewTools};
use sculpt_editor_types::{
    SculptAreaTools, SculptBrushes, SculptCommands, SculptFilters, SculptGuards, SculptPivots,
    SculptRemakes, SculptSections,
};
use std::sync::Arc;
use tool::SculptTool;
use toolbar::SculptButtons;

/// Id of the workspace.
const WORKSPACE: &str = "sculpt";
/// Id of the panel with all the brushes.
const BRUSHES: &str = "sculpt.brushes";
/// Id of the panel with the settings of the current brush.
const BRUSH: &str = "sculpt.brush";
/// Id of the panel with what changes a whole sculpture.
const MASK: &str = "sculpt.mask";
/// Id of the panel with what makes the faces again.
const MESH: &str = "sculpt.mesh";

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
        registrar.extension_point::<SculptCommands>();
        registrar.extension_point::<SculptGuards>();
        registrar.extension_point::<SculptAreaTools>();
        registrar.extension_point::<SculptFilters>();
        registrar.extension_point::<SculptPivots>();
        registrar.extension_point::<SculptRemakes>();
        registrar.extension_point::<SculptSections>();
        registrar.extension_point::<Falloffs>();
        registrar.workspace(
            Workspace::new(WORKSPACE, "Sculpture", Icon::Bump)
                .order(15)
                .panel(BRUSHES, Place::Left)
                .panel("scene.hierarchy", Place::Left)
                .panel("scene.viewport", Place::Center)
                .panel(BRUSH, Place::Right)
                .panel(MASK, Place::Right)
                .panel(MESH, Place::Right)
                .with_own_tools(),
        );
        registrar.workspace_panel(BRUSHES, BrushesPanel::default());
        registrar.workspace_panel(BRUSH, BrushPanel);
        registrar.workspace_panel(MASK, CommandPanel);
        registrar.workspace_panel(MESH, RemakePanel);
        registrar.provide::<ViewButtons>(Box::new(CommandMenus));
        for overlay in overlays() {
            registrar.provide::<ViewOverlays>(Box::new(overlay));
        }
        registrar.provide::<ViewTools>(Box::new(SculptTool));
        actions::register(registrar);
        registrar.provide::<ToolbarParts>(Box::new(SculptButtons));
        registrar.action(change::look());
        registrar.action(area::look());
        registrar.action(filter::look());
        registrar.action(transform::look());
        registrar.action(spread::look());
    }
}

/// What is drawn over a sculpture: the groups of faces in color, then what is protected, darker.
fn overlays() -> [ViewOverlay; 2] {
    let all = [
        ("Face groups", include_str!("groups.json")),
        ("Mask", include_str!("mask.json")),
    ];
    all.map(|(label, pipeline)| ViewOverlay {
        label,
        is_shown_at_first: true,
        pipeline: Arc::new(Pipeline::from_text(pipeline).expect("the file of the plugin is valid")),
    })
}
