//! What the user draws in the view: shapes, with their base first, and surfaces, face by face.

mod build;
mod draw;
mod shape;
mod work_plane;

use build::BuildTool;
use draw::DrawTool;
use editor_api::ui_kit::Language;
use editor_api::{EditorPlugin, EditorRegistrar, export_editor_plugin};
use engine_api::Manifest;
use modeling_editor_types::MeshTools;

#[derive(Default)]
struct DrawToolsEditor;

export_editor_plugin!(DrawToolsEditor);

impl EditorPlugin for DrawToolsEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("draw_tools_editor", env!("CARGO_PKG_VERSION")).depends_on("mesh_operations")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.texts(Language::French, include_str!("../texts/fr.json"));
        for shape in &shape::SHAPES {
            registrar.provide::<MeshTools>(Box::new(DrawTool(shape)));
        }
        registrar.provide::<MeshTools>(Box::new(BuildTool));
    }
}
