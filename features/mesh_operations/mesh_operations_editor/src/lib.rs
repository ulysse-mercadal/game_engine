//! Puts the operations on meshes in the menus and on the keys of the workspace of modeling.

mod add;
mod change;
mod marks;
mod remove;
mod select;

use editor_api::ui_kit::Language;
use editor_api::{EditorPlugin, EditorRegistrar, export_editor_plugin};
use engine_api::Manifest;
use modeling_editor_types::OperationLooks;

#[derive(Default)]
struct MeshOperationsEditor;

export_editor_plugin!(MeshOperationsEditor);

impl EditorPlugin for MeshOperationsEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("mesh_operations_editor", env!("CARGO_PKG_VERSION"))
            .depends_on("mesh_operations")
    }

    /// Operations are in the menus in the order of these lists.
    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.texts(Language::French, include_str!("../texts/fr.json"));
        let looks = [
            add::looks(),
            select::looks(),
            change::looks(),
            marks::looks(),
            remove::looks(),
        ];
        for look in looks.into_iter().flatten() {
            registrar.provide::<OperationLooks>(Box::new(look));
        }
    }
}
