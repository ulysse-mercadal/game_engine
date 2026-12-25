//! Makes skeletons in the view, attaches meshes to them, and paints their weights.

mod actions;
mod tool;
mod weights;

use editor_api::ui_kit::Language;
use editor_api::{EditorPlugin, EditorRegistrar, export_editor_plugin};
use engine_api::Manifest;
use scene_editor_types::ViewTools;
use tool::BoneTool;

#[derive(Default)]
struct RigEditor;

export_editor_plugin!(RigEditor);

impl EditorPlugin for RigEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("rig_editor", env!("CARGO_PKG_VERSION"))
            .depends_on("rig")
            .depends_on("rig_view")
            .depends_on("modeling")
            .depends_on("overlay")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.texts(Language::French, include_str!("../texts/fr.json"));
        registrar.provide::<ViewTools>(Box::new(BoneTool));
        weights::register(registrar);
        for action in actions::all() {
            registrar.action(action);
        }
    }
}
