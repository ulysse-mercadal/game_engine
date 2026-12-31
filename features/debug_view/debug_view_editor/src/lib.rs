//! Lists the ways to look at a scene in its view.

use editor_api::ui_kit::{Icon, Language};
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
        let (work, check) = (ViewModeUse::Work, ViewModeUse::Check);
        for (label, usage, icon, is_opaque, pipeline) in [
            (
                "Wireframe",
                work,
                Icon::Grid,
                false,
                include_str!("wireframe.json"),
            ),
            (
                "Solid",
                work,
                Icon::Sphere,
                true,
                include_str!("solid.json"),
            ),
            (
                "Material preview",
                work,
                Icon::Material,
                false,
                include_str!("material_preview.json"),
            ),
            ("Unlit", check, Icon::Blob, true, include_str!("unlit.json")),
            (
                "Normals",
                check,
                Icon::AlongNormals,
                true,
                include_str!("normals.json"),
            ),
            (
                "Depth",
                check,
                Icon::Layer,
                true,
                include_str!("depth.json"),
            ),
        ] {
            registrar.provide::<ViewModes>(Box::new(ViewMode {
                label,
                usage,
                icon,
                is_opaque,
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
