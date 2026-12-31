//! The workspace where the user makes and changes meshes. What can be done to them comes from
//! other plugins: operations and modifiers.

mod add_mesh;
mod aimed;
mod analysis;
mod area;
mod clipboard;
mod cursor;
mod cursor_tool;
mod display;
mod drag;
mod edit_mode;
mod files;
mod footer;
mod handle;
mod held_tool;
mod hint;
mod in_edit;
mod keys;
mod last_operation;
mod layers;
mod lesson;
mod lesson_example;
mod lesson_play;
mod lists;
mod magnet;
mod menu_layout;
mod menus;
mod mesh_actions;
mod modifier_actions;
mod modifier_film;
mod modifiers_panel;
mod motion;
mod next_motion;
mod object_area;
mod object_drag;
mod object_entries;
mod object_mode;
mod objects;
mod operation_handles;
mod operations;
mod outline;
mod own_lessons;
mod own_tool;
mod pick;
mod pivot;
mod readout;
mod search;
mod see_through;
mod state;
mod targets;
mod tool;
mod tool_panel;
mod toolbar;
mod tools_panel;
mod view_keys;
mod wires;
mod wrap;

use asset_editor_types::AssetKinds;
use editor_api::ui_kit::{Icon, Language};
use editor_api::{
    ComponentLook, EditorPlugin, EditorRegistrar, FieldKind, FieldLook, FooterParts, Place,
    Previewers, SavedFiles, ToolbarParts, Workspace, export_editor_plugin,
};
use engine_api::Manifest;
use files::{MeshKind, SavedMeshes};
use inspector_editor_types::{ObjectTitles, ValueEditors};
use modeling_editor_types::{
    CheckLooks, MODELING, MagnetOptions, MenuActions, MeshTools, ModifierBindings, ModifierLooks,
    ModifierParts, OperationLooks,
};
use modifiers_panel::ModifiersPanel;
use render_api::Pipeline;
use scene_editor_types::{
    ViewBoxes, ViewButtons, ViewDisplays, ViewMarks, ViewMenuParts, ViewOverlay, ViewOverlays,
    ViewTools,
};
use std::sync::Arc;
use tool::ModelingTool;
use tool_panel::ToolPanel;
use toolbar::EditModes;
use tools_panel::ToolsPanel;

/// The settings are under the objects of the scene, which leave them most of the column.
const SETTINGS: Place = Place::Below("scene.hierarchy");
const SETTINGS_SHARE: f32 = 0.65;

const TOOLS: &str = "modeling.tools";
const TOOL: &str = "modeling.tool";
const MODIFIERS: &str = "modeling.modifiers";

#[derive(Default)]
struct ModelingEditor;

export_editor_plugin!(ModelingEditor);

impl EditorPlugin for ModelingEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("modeling_editor", env!("CARGO_PKG_VERSION"))
            .depends_on("modeling_view")
            .depends_on("overlay")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.texts(Language::French, include_str!("../texts/fr.json"));
        mesh_actions::register(registrar);
        modifier_actions::register(registrar);
        clipboard::register(registrar);
        registrar.workspace(workspace());
        let lessons = lesson::LessonCard::default();
        registrar.workspace_panel(TOOLS, ToolsPanel::new(lessons.clone()));
        registrar.workspace_panel(TOOL, ToolPanel);
        registrar.workspace_panel(MODIFIERS, ModifiersPanel(lessons.clone()));
        registrar.extension_point::<OperationLooks>();
        registrar.extension_point::<CheckLooks>();
        registrar.extension_point::<MagnetOptions>();
        registrar.extension_point::<MenuActions>();
        registrar.extension_point::<MeshTools>();
        registrar.extension_point::<ModifierLooks>();
        registrar.extension_point::<ModifierBindings>();
        registrar.extension_point::<ModifierParts>();
        cursor::register(registrar);
        registrar.action(magnet::action());
        registrar.action(pivot::action());
        registrar.action(display::action());
        registrar.action(analysis::show_action());
        registrar.action(analysis::check_action());
        registrar.extension_point::<ValueEditors>();
        registrar.extension_point::<ObjectTitles>();
        registrar.provide::<ViewTools>(Box::new(ModelingTool));
        registrar.provide::<ToolbarParts>(Box::new(EditModes));
        registrar.provide::<ToolbarParts>(Box::new(pivot::PivotChoice));
        registrar.provide::<ToolbarParts>(Box::new(magnet::MagnetToggle));
        registrar.provide::<FooterParts>(Box::new(footer::KeysAndCounts));
        registrar.provide::<ViewButtons>(Box::new(lists::ActionLists));
        registrar.provide::<ViewButtons>(Box::new(see_through::SeeThroughToggle));
        registrar.provide::<ViewMenuParts>(Box::new(lists::SightEntries));
        registrar.provide::<ViewDisplays>(Box::new(display::DisplayEntries));
        registrar.provide::<ViewDisplays>(Box::new(analysis::AnalysisEntry));
        registrar.provide::<ViewBoxes>(Box::new(last_operation::LastOperationBox));
        registrar.provide::<ViewBoxes>(Box::new(analysis::AnalysisBox));
        registrar.provide::<ViewBoxes>(Box::new(lesson::LessonBox(lessons)));
        registrar.provide::<SavedFiles>(Box::new(SavedMeshes));
        registrar.provide::<Previewers>(Box::new(in_edit::WholeMesh));
        registrar.provide::<AssetKinds>(Box::new(MeshKind));
        registrar.provide::<ViewMarks>(Box::new(wires::WireMarks));
        registrar.provide::<ViewOverlays>(Box::new(cage()));
        let file = FieldLook::new("path", "File").kind(FieldKind::File(MeshKind::ID));
        let source = ComponentLook::new("edit_mesh.source", Icon::Mesh);
        registrar.component(source.named("Editable mesh").field(file));
        registrar.component(ComponentLook::hidden("modeling.stacked"));
    }
}

fn workspace() -> Workspace {
    Workspace::new(MODELING, "Modeling", Icon::Mesh)
        .order(10)
        .with_own_tools()
        .with_common_actions()
        .panel("scene.viewport", Place::Center)
        .panel(TOOLS, Place::Left)
        .panel("scene.hierarchy", Place::Right)
        .split_panel(TOOL, SETTINGS, SETTINGS_SHARE)
        .panel("inspector.entity", SETTINGS)
        .panel(MODIFIERS, SETTINGS)
}

/// The vertices, the edges and the faces of the mesh that the user edits.
fn cage() -> ViewOverlay {
    ViewOverlay {
        label: "Edited mesh",
        is_shown_at_first: true,
        pipeline: pipeline(include_str!("cage.json")),
    }
}

/// A pipeline of the plugin.
///
/// # Arguments
///
/// * `text` - Its file.
///
/// # Panics
///
/// Panics if the file is not valid.
fn pipeline(text: &str) -> Arc<Pipeline> {
    let pipeline = Pipeline::from_text(text);
    Arc::new(pipeline.expect("the file of the plugin is valid"))
}
