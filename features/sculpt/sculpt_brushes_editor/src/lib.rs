//! The brushes that sculpt.

mod mask;
mod mask_changes;
mod pull;
mod shared;
mod smooth;
mod volume;

use editor_api::ui_kit::Language;
use editor_api::{EditorPlugin, EditorRegistrar, export_editor_plugin};
use engine_api::Manifest;
use sculpt_editor_types::{MaskChange, MaskChanges, SculptBrushKind, SculptBrushes};

#[derive(Default)]
struct SculptBrushesEditor;

export_editor_plugin!(SculptBrushesEditor);

impl EditorPlugin for SculptBrushesEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("sculpt_brushes_editor", env!("CARGO_PKG_VERSION"))
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.texts(Language::French, include_str!("../texts/fr.json"));
        for (order, brush) in (0..).zip(brushes()) {
            registrar.provide::<SculptBrushes>(Box::new(SculptBrushKind { order, ..brush }));
        }
        for change in mask_changes() {
            registrar.provide::<MaskChanges>(Box::new(change));
        }
    }
}

/// Every brush, in the order of the panel.
pub fn brushes() -> impl Iterator<Item = SculptBrushKind> {
    let all = volume::ALL.into_iter().chain(smooth::ALL);
    all.chain(pull::ALL).chain(mask::ALL)
}

/// Every change of a whole mask, in the order of the menu.
pub fn mask_changes() -> impl Iterator<Item = MaskChange> {
    let all = (0..).zip(mask_changes::ALL);
    all.map(|(order, change)| MaskChange { order, ..change })
}
