//! Rulers that the user lays in the view, to read distances and angles.

mod lessons;
mod measure;
mod ruler;

pub use ruler::{HeldPart, Part, Ruler, Rulers};

use editor_api::ui_kit::Language;
use editor_api::{EditorPlugin, EditorRegistrar, export_editor_plugin};
use engine_api::Manifest;
use measure::MeasureTool;
use modeling_editor_types::MeshTools;

#[derive(Default)]
struct MeasureToolEditor;

export_editor_plugin!(MeasureToolEditor);

impl EditorPlugin for MeasureToolEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("measure_tool_editor", env!("CARGO_PKG_VERSION"))
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.texts(Language::French, include_str!("../texts/fr.json"));
        registrar.provide::<MeshTools>(Box::new(MeasureTool));
    }
}
