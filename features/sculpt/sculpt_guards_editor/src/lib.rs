//! What keeps a part of a sculpture from the brushes while the user makes a stroke.

mod guards;

use editor_api::ui_kit::Language;
use editor_api::{EditorPlugin, EditorRegistrar, export_editor_plugin};
use engine_api::Manifest;
use sculpt_editor_types::{SculptGuardKind, SculptGuards};

#[derive(Default)]
struct SculptGuardsEditor;

export_editor_plugin!(SculptGuardsEditor);

impl EditorPlugin for SculptGuardsEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("sculpt_guards_editor", env!("CARGO_PKG_VERSION"))
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.texts(Language::French, include_str!("../texts/fr.json"));
        for guard in guards() {
            registrar.provide::<SculptGuards>(Box::new(guard));
        }
    }
}

/// Every guard, in the order of the panel.
pub fn guards() -> impl Iterator<Item = SculptGuardKind> {
    let all = (0..).zip(guards::ALL);
    all.map(|(order, guard)| SculptGuardKind { order, ..guard })
}
