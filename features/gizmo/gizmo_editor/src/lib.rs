//! Tools that move, turn and resize objects with the mouse in the view of the scene.

mod change;
mod drag;
mod gizmo;
mod shapes;
mod tool;
mod toolbar;

use editor_api::ui_kit::Language;
use editor_api::{EditorPlugin, EditorRegistrar, ToolbarParts, export_editor_plugin};
use engine_api::Manifest;
use scene_editor_types::ViewTools;
use tool::{Kind, TransformTool};
use toolbar::{AxesChoice, SnapControls};

#[derive(Default)]
struct GizmoEditor;

export_editor_plugin!(GizmoEditor);

impl EditorPlugin for GizmoEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("gizmo_editor", env!("CARGO_PKG_VERSION")).depends_on("scene")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.texts(Language::French, include_str!("../texts/fr.json"));
        for kind in [Kind::Move, Kind::Turn, Kind::Scale] {
            registrar.provide::<ViewTools>(Box::new(TransformTool(kind)));
        }
        registrar.provide::<ToolbarParts>(Box::new(AxesChoice));
        registrar.provide::<ToolbarParts>(Box::new(SnapControls));
    }
}
