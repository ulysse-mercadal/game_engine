//! Creates and changes materials in the editor.

mod actions;
mod files;
mod image_field;
mod mesh_parts;
mod panel;
mod slots;
mod surface;

use asset_editor_types::AssetKinds;
use editor_api::ui_kit::Language;
use editor_api::{EditorPlugin, EditorRegistrar, Place, SavedFiles, export_editor_plugin};
use engine_api::Manifest;
use files::{MaterialKind, SavedMaterials};
use material_editor_types::MaterialSlots;
use panel::MaterialPanel;

#[derive(Default)]
struct MaterialEditor;

export_editor_plugin!(MaterialEditor);

impl EditorPlugin for MaterialEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("material_editor", env!("CARGO_PKG_VERSION")).depends_on("material")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.texts(Language::French, include_str!("../texts/fr.json"));
        registrar.panel("material.material", Place::Right, MaterialPanel::default());
        registrar.provide::<SavedFiles>(Box::new(SavedMaterials));
        registrar.provide::<AssetKinds>(Box::new(MaterialKind));
        actions::register(registrar);
        for slot in slots::ALL {
            registrar.provide::<MaterialSlots>(Box::new(slot));
        }
    }
}
