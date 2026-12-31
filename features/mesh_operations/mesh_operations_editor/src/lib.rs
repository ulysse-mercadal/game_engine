//! Puts the operations on meshes in the menus and on the keys of the workspace of modeling.

mod add;
mod align;
mod auto_merge;
mod change;
mod clean;
mod cut;
mod elements;
mod faces;
mod groups;
mod kept;
mod lessons;
mod marks;
mod menu_places;
mod moves;
mod normals;
mod open;
mod remove;
mod select;
mod select_by;
mod spread;
mod sweep;
mod symmetry;
mod whole;

use auto_merge::AutoMergeOption;
use editor_api::ui_kit::Language;
use editor_api::{EditorPlugin, EditorRegistrar, ToolbarParts, export_editor_plugin};
use engine_api::Manifest;
use modeling_editor_types::{MagnetOptions, OperationLook, OperationLooks};
use spread::SpreadToggle;
use symmetry::SymmetryToggle;

#[derive(Default)]
struct MeshOperationsEditor;

export_editor_plugin!(MeshOperationsEditor);

impl EditorPlugin for MeshOperationsEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("mesh_operations_editor", env!("CARGO_PKG_VERSION"))
            .depends_on("mesh_operations")
    }

    /// Operations that have no place of their own are in the menus in the order of these lists.
    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.texts(Language::French, include_str!("../texts/fr.json"));
        for look in looks() {
            let look = menu_places::put_in_menus(look);
            registrar.provide::<OperationLooks>(Box::new(look));
        }
        normals::register(registrar);
        registrar.action(spread::action());
        registrar.provide::<ToolbarParts>(Box::new(SpreadToggle));
        registrar.action(symmetry::action());
        registrar.provide::<ToolbarParts>(Box::new(SymmetryToggle));
        registrar.action(auto_merge::action());
        registrar.provide::<MagnetOptions>(Box::new(AutoMergeOption));
    }
}

/// How to show all the operations.
fn looks() -> impl Iterator<Item = OperationLook> {
    let looks = [
        add::looks(),
        select::looks(),
        select_by::looks(),
        change::looks(),
        align::looks(),
        moves::looks(),
        sweep::looks(),
        faces::looks(),
        open::looks(),
        cut::looks(),
        marks::looks(),
        groups::looks(),
        normals::looks(),
        remove::looks(),
        clean::looks(),
        whole::looks(),
    ];
    looks.into_iter().flatten()
}
