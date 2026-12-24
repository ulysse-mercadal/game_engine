//! Adds the grid and the lines around objects to the view of the scene.

use editor_api::ui_kit::{Icon, Language};
use editor_api::{EditorPlugin, EditorRegistrar, export_editor_plugin};
use engine_api::Manifest;
use render_api::Pipeline;
use scene_editor_types::{ViewOverlay, ViewOverlays};
use std::sync::Arc;

#[derive(Default)]
struct OverlayEditor;

export_editor_plugin!(OverlayEditor);

impl EditorPlugin for OverlayEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("overlay_editor", env!("CARGO_PKG_VERSION"))
            .depends_on("scene")
            .depends_on("overlay")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.texts(Language::French, include_str!("../texts/fr.json"));
        for (label, icon, pipeline) in [
            ("Grid", Icon::Grid, include_str!("grid.json")),
            ("Outlines", Icon::Select, include_str!("outline.json")),
        ] {
            let pipeline = Pipeline::from_text(pipeline).expect("the pipeline is valid");
            registrar.provide::<ViewOverlays>(Box::new(ViewOverlay {
                label,
                icon,
                pipeline: Arc::new(pipeline),
            }));
        }
    }
}
