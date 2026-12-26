//! What changes the shape or the colors of a whole sculpture, more or less strongly.

mod cloth;
mod colors;
mod details;
mod even;
mod whole;

use editor_api::ui_kit::Language;
use editor_api::{EditorPlugin, EditorRegistrar, export_editor_plugin};
use engine_api::Manifest;
use sculpt_editor_types::{SculptFilterKind, SculptFilters};

#[derive(Default)]
struct SculptFiltersEditor;

export_editor_plugin!(SculptFiltersEditor);

impl EditorPlugin for SculptFiltersEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("sculpt_filters_editor", env!("CARGO_PKG_VERSION"))
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.texts(Language::French, include_str!("../texts/fr.json"));
        for filter in filters() {
            registrar.provide::<SculptFilters>(Box::new(filter));
        }
    }
}

/// Every filter, in the order of the menu.
pub fn filters() -> impl Iterator<Item = SculptFilterKind> {
    let all = even::ALL
        .into_iter()
        .chain(details::ALL)
        .chain(whole::ALL)
        .chain(cloth::ALL)
        .chain(colors::ALL);
    (0..)
        .zip(all)
        .map(|(order, filter)| SculptFilterKind { order, ..filter })
}
