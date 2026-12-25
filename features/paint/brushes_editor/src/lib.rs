//! The brushes of the editor, with what they can be mixed with.

mod blend;
mod brush;
mod falloff;

use editor_api::ui_kit::Language;
use editor_api::{EditorPlugin, EditorRegistrar, export_editor_plugin};
use engine_api::Manifest;
use paint_editor_types::{BlendModes, Brushes, Falloffs};

#[derive(Default)]
struct BrushesEditor;

export_editor_plugin!(BrushesEditor);

impl EditorPlugin for BrushesEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("brushes_editor", env!("CARGO_PKG_VERSION"))
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.texts(Language::French, include_str!("../texts/fr.json"));
        for brush in brush::ALL {
            registrar.provide::<Brushes>(Box::new(brush));
        }
        for mode in blend::all() {
            registrar.provide::<BlendModes>(Box::new(mode));
        }
        for shape in falloff::all() {
            registrar.provide::<Falloffs>(Box::new(shape));
        }
    }
}
