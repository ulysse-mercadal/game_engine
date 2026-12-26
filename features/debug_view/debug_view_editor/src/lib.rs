//! Lists the ways to look at a scene in its view.

use editor_api::egui::Key;
use editor_api::ui_kit::Language;
use editor_api::{EditorPlugin, EditorRegistrar, export_editor_plugin};
use engine_api::Manifest;
use render_api::Pipeline;
use scene_editor_types::{ViewMode, ViewModeUse, ViewModes, ViewOverlay, ViewOverlays};
use std::sync::Arc;

#[derive(Default)]
struct DebugViewEditor;

export_editor_plugin!(DebugViewEditor);

impl EditorPlugin for DebugViewEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("debug_view_editor", env!("CARGO_PKG_VERSION"))
            .depends_on("scene")
            .depends_on("debug_view")
            .depends_on("overlay")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.texts(Language::French, include_str!("../texts/fr.json"));
        for (label, pipeline) in [
            ("Solid", include_str!("solid.json")),
            ("Material preview", include_str!("material_preview.json")),
        ] {
            registrar.provide::<ViewModes>(Box::new(ViewMode {
                label,
                usage: ViewModeUse::Work,
                key: None,
                pipeline: read(pipeline),
            }));
        }
        for (label, key, pipeline) in [
            ("Unlit", Key::Num2, include_str!("unlit.json")),
            ("Wireframe", Key::Num3, include_str!("wireframe.json")),
            ("Normals", Key::Num4, include_str!("normals.json")),
            ("Depth", Key::Num5, include_str!("depth.json")),
        ] {
            registrar.provide::<ViewModes>(Box::new(ViewMode {
                label,
                usage: ViewModeUse::Check,
                key: Some(key),
                pipeline: read(pipeline),
            }));
        }
        registrar.provide::<ViewOverlays>(Box::new(ViewOverlay {
            label: "Wireframe over the objects",
            is_shown_at_first: false,
            pipeline: read(include_str!("wires.json")),
        }));
    }
}

/// A pipeline of the plugin.
///
/// # Arguments
///
/// * `text` - Its file.
///
/// # Panics
///
/// Panics if the file is not valid.
fn read(text: &str) -> Arc<Pipeline> {
    Arc::new(Pipeline::from_text(text).expect("the pipeline is valid"))
}
