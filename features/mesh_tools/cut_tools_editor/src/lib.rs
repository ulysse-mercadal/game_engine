//! What cuts a mesh along what the user draws in the view.

mod bisect;
mod knife;
mod lessons;

use bisect::BisectTool;
use editor_api::ui_kit::Language;
use editor_api::{EditorPlugin, EditorRegistrar, export_editor_plugin};
use engine_api::Manifest;
use knife::KnifeTool;
use modeling_editor_types::MeshTools;

#[derive(Default)]
struct CutToolsEditor;

export_editor_plugin!(CutToolsEditor);

impl EditorPlugin for CutToolsEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("cut_tools_editor", env!("CARGO_PKG_VERSION")).depends_on("mesh_operations")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.texts(Language::French, include_str!("../texts/fr.json"));
        registrar.provide::<MeshTools>(Box::new(KnifeTool));
        registrar.provide::<MeshTools>(Box::new(BisectTool));
    }
}
