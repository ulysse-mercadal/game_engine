//! What the user can do to a part of the view that they draw over a sculpture.

mod tools;
mod trim;

use editor_api::ui_kit::Language;
use editor_api::{EditorPlugin, EditorRegistrar, export_editor_plugin};
use engine_api::Manifest;
use sculpt_editor_types::{AreaTool, SculptAreaTools};

#[derive(Default)]
struct SculptAreasEditor;

export_editor_plugin!(SculptAreasEditor);

impl EditorPlugin for SculptAreasEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("sculpt_areas_editor", env!("CARGO_PKG_VERSION"))
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.texts(Language::French, include_str!("../texts/fr.json"));
        for tool in tools() {
            registrar.provide::<SculptAreaTools>(Box::new(tool));
        }
    }
}

/// Every tool, in the order of the toolbar.
pub fn tools() -> impl Iterator<Item = AreaTool> {
    (0..)
        .zip(tools::ALL)
        .map(|(order, tool)| AreaTool { order, ..tool })
}
