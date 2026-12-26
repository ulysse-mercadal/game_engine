//! The brushes that sculpt.

mod pull;
mod smooth;
mod volume;

use editor_api::ui_kit::Language;
use editor_api::{EditorPlugin, EditorRegistrar, export_editor_plugin};
use engine_api::Manifest;
use sculpt_editor_types::SculptBrushes;

#[derive(Default)]
struct SculptBrushesEditor;

export_editor_plugin!(SculptBrushesEditor);

impl EditorPlugin for SculptBrushesEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("sculpt_brushes_editor", env!("CARGO_PKG_VERSION"))
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.texts(Language::French, include_str!("../texts/fr.json"));
        for brush in volume::ALL.iter().chain(&smooth::ALL).chain(&pull::ALL) {
            registrar.provide::<SculptBrushes>(Box::new(*brush));
        }
    }
}
