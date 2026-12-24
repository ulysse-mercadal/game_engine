//! Lists the ways to look at a scene in its view.

use editor_api::egui::Key;
use editor_api::{EditorPlugin, EditorRegistrar, export_editor_plugin};
use engine_api::Manifest;
use render_api::Pipeline;
use scene_editor_types::{ViewMode, ViewModes};
use std::sync::Arc;

#[derive(Default)]
struct DebugViewEditor;

export_editor_plugin!(DebugViewEditor);

impl EditorPlugin for DebugViewEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("debug_view_editor", env!("CARGO_PKG_VERSION"))
            .depends_on("scene")
            .depends_on("debug_view")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        for (label, key, pipeline) in [
            ("Non éclairé", Key::Num2, include_str!("unlit.json")),
            ("Fil de fer", Key::Num3, include_str!("wireframe.json")),
            ("Normales", Key::Num4, include_str!("normals.json")),
            ("Profondeur", Key::Num5, include_str!("depth.json")),
        ] {
            let pipeline = Pipeline::from_text(pipeline).expect("the pipeline is valid");
            registrar.provide::<ViewModes>(Box::new(ViewMode {
                label,
                key: Some(key),
                pipeline: Arc::new(pipeline),
            }));
        }
    }
}
