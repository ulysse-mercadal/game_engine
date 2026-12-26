//! Attaches objects to the vertices of a mesh.

mod attach;
mod marks;

use editor_api::ui_kit::{Icon, Language};
use editor_api::{ComponentLook, EditorPlugin, EditorRegistrar, FieldLook, export_editor_plugin};
use engine_api::Manifest;
use scene_editor_types::ViewMarks;

#[derive(Default)]
struct VertexPointsEditor;

export_editor_plugin!(VertexPointsEditor);

impl EditorPlugin for VertexPointsEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("vertex_points_editor", env!("CARGO_PKG_VERSION")).depends_on("vertex_points")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.texts(Language::French, include_str!("../texts/fr.json"));
        let look = ComponentLook::new("vertex_points.point", Icon::Vertex);
        let look = look.named("Point of a mesh").added_elsewhere();
        registrar.component(look.field(FieldLook::new("vertices", "Vertices")));
        registrar.provide::<ViewMarks>(Box::new(marks::PointMarks));
        attach::register(registrar);
    }
}
