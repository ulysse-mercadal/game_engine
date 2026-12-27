//! The brushes that sculpt.

mod border;
mod cloth;
mod limb;
mod mark;
mod paint;
mod pose;
mod project;
mod pull;
mod relief;
mod shared;
mod smooth;
mod tidy;
mod volume;
mod walk;

use editor_api::ui_kit::Language;
use editor_api::{EditorPlugin, EditorRegistrar, export_editor_plugin};
use engine_api::Manifest;
use sculpt_editor_types::{SculptBrushKind, SculptBrushes};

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
    }
}

/// Every brush, in the order of the panel.
pub fn brushes() -> impl Iterator<Item = SculptBrushKind> {
    let all = volume::ALL.into_iter().chain(smooth::ALL);
    let all = all.chain(pull::ALL).chain(tidy::ALL);
    let all = all.chain(mark::ALL).chain(paint::ALL);
    all.chain(cloth::ALL)
}
