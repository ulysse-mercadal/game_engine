//! Handles around what is selected, that move, turn and resize it, or extrude it around the cursor.

mod cage;
mod gizmo;
mod lessons;
mod selected;
mod spin;

use cage::CageTool;
use editor_api::ui_kit::Language;
use editor_api::{EditorPlugin, EditorRegistrar, export_editor_plugin};
use engine_api::Manifest;
use gizmo::GizmoTool;
use modeling_editor_types::MeshTools;
use spin::SpinTool;

#[derive(Default)]
struct TransformToolsEditor;

export_editor_plugin!(TransformToolsEditor);

impl EditorPlugin for TransformToolsEditor {
    fn manifest(&self) -> Manifest {
        let manifest = Manifest::new("transform_tools_editor", env!("CARGO_PKG_VERSION"));
        manifest.depends_on("mesh_operations")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.texts(Language::French, include_str!("../texts/fr.json"));
        registrar.provide::<MeshTools>(Box::new(CageTool));
        for tool in [
            GizmoTool::Move,
            GizmoTool::Rotate,
            GizmoTool::Resize,
            GizmoTool::All,
        ] {
            registrar.provide::<MeshTools>(Box::new(tool));
        }
        registrar.provide::<MeshTools>(Box::new(SpinTool));
    }
}
