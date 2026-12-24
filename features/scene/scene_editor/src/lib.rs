//! Panels that show the scene: its entities, and what it looks like.

mod hierarchy;
mod orbit;
mod picking;
mod viewport;

use editor_api::{EditorPlugin, EditorRegistrar, Place, export_editor_plugin};
use engine_api::Manifest;
use hierarchy::Hierarchy;
use viewport::Viewport;

#[derive(Default)]
struct SceneEditor;

export_editor_plugin!(SceneEditor);

impl EditorPlugin for SceneEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("scene_editor", env!("CARGO_PKG_VERSION")).depends_on("scene")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.panel("scene.hierarchy", Place::Left, Hierarchy);
        registrar.panel("scene.viewport", Place::Center, Viewport::default());
    }
}
